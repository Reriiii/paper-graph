//! Per-client reuse of numeric retrieval results. Never store input text.
use super::{
    CallContext, Counts, EmbeddingRequest, EmbeddingResponse, ModelError, NVIDIA_EMBED,
    NVIDIA_RERANK, Rankings, Timer,
};
use domain::ids::TopicId;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    future::Future,
    sync::Mutex,
    time::{Duration, Instant},
};

const CAPACITY: usize = 32;
const TTL: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(super) struct Queries(Mutex<VecDeque<Entry>>);

struct Entry {
    key: Key,
    values: Vec<f32>,
    created: Instant,
}

#[derive(PartialEq, Eq)]
struct Key(TopicId, [u8; 32]);

fn key(topic: TopicId, model: &str, query: &str, passages: &[&str]) -> Key {
    let mut hash = Sha256::new();
    // Length-prefix every field so excerpt boundaries and order are significant.
    for field in [model, query].into_iter().chain(passages.iter().copied()) {
        hash.update(field.len().to_le_bytes());
        hash.update(field.as_bytes());
    }
    Key(topic, hash.finalize().into())
}

impl Queries {
    fn get(&self, key: &Key, stage: &'static str) -> Option<Vec<f32>> {
        // Contention or poisoning is a miss. Never hold a lock across inference.
        let mut entries = self.0.try_lock().ok()?;
        entries.retain(|e| e.created.elapsed() < TTL);
        let values = entries.iter().find(|e| e.key == *key)?.values.clone();
        drop(entries);
        Timer::start(stage).finish("cache_hit");
        Some(values)
    }

    fn insert(&self, key: Key, values: &[f32]) {
        if let Ok(mut entries) = self.0.try_lock() {
            entries.retain(|e| e.key != key);
            if entries.len() >= CAPACITY {
                entries.pop_front();
            }
            entries.push_back(Entry {
                key,
                values: values.to_vec(),
                created: Instant::now(),
            });
        }
    }

    pub(super) async fn resolve(
        &self,
        request: &EmbeddingRequest,
        fetch: impl Future<Output = Result<EmbeddingResponse, ModelError>>,
    ) -> Result<EmbeddingResponse, ModelError> {
        let (Some(topic), [query]) = (request.context.topic_id, request.inputs.as_slice()) else {
            return fetch.await;
        };
        if request.context.model != NVIDIA_EMBED || request.dimensions != 512 || query.len() > 4096
        {
            return fetch.await;
        }
        let key = key(topic, NVIDIA_EMBED, query, &[]);
        if let Some(vector) = self.get(&key, "query") {
            return Ok(EmbeddingResponse {
                embeddings: vec![vector],
                usage: Counts::default().usage(NVIDIA_EMBED),
            });
        }
        // The provider validates shape, ordering and finiteness before returning.
        let response = fetch.await?;
        if let [vector] = response.embeddings.as_slice() {
            self.insert(key, vector);
        }
        Ok(response)
    }

    pub(super) async fn rerank(
        &self,
        ctx: &CallContext,
        query: &str,
        passages: &[&str],
        fetch: impl Future<Output = Result<Rankings, ModelError>>,
    ) -> Result<Rankings, ModelError> {
        let Some(topic) = ctx.topic_id else {
            return fetch.await;
        };
        if ctx.model != NVIDIA_RERANK || query.len() > 4096 || !(1..=128).contains(&passages.len())
        {
            return fetch.await;
        }
        let key = key(topic, NVIDIA_RERANK, query, passages);
        if let Some(scores) = self.get(&key, "rerank") {
            return Ok(Rankings {
                scores,
                usage: Counts::default().usage(NVIDIA_RERANK),
            });
        }
        let response = fetch.await?;
        if response.scores.len() == passages.len() && response.scores.iter().all(|s| s.is_finite())
        {
            self.insert(key, &response.scores);
        }
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::{CallContext, Usage};
    use domain::enums::UsageOperation;

    fn query(id: i64) -> EmbeddingRequest {
        EmbeddingRequest {
            context: CallContext {
                topic_id: Some(TopicId::new(id)),
                operation: UsageOperation::Embed,
                model: NVIDIA_EMBED.into(),
            },
            dimensions: 512,
            inputs: vec!["public query".into()],
        }
    }
    async fn ok() -> Result<EmbeddingResponse, ModelError> {
        Ok(EmbeddingResponse {
            embeddings: vec![vec![0.5; 512]],
            usage: Usage {
                model: NVIDIA_EMBED.into(),
                input_tokens: 12,
                output_tokens: 0,
            },
        })
    }
    async fn unavailable() -> Result<EmbeddingResponse, ModelError> {
        Err(ModelError::Timeout)
    }

    #[tokio::test]
    async fn reuse_is_exact_scoped_and_free() -> Result<(), ModelError> {
        let cache = Queries::default();
        let mut q = query(1);
        assert!(cache.resolve(&q, unavailable()).await.is_err());
        let fresh = cache.resolve(&q, ok()).await?;
        let cached = cache.resolve(&q, unavailable()).await?;
        assert_eq!(fresh.embeddings, cached.embeddings);
        assert_eq!(cached.usage.input_tokens, 0);
        assert!(cache.resolve(&query(2), unavailable()).await.is_err());
        assert!(Queries::default().resolve(&q, unavailable()).await.is_err());
        q.dimensions = 256;
        assert!(cache.resolve(&q, unavailable()).await.is_err());
        q.dimensions = 512;
        q.inputs = vec!["another question".into()];
        assert!(cache.resolve(&q, unavailable()).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn scores_require_the_same_topic_and_ordered_excerpts() -> Result<(), ModelError> {
        let cache = Queries::default();
        let mut ctx = query(1).context;
        ctx.model = NVIDIA_RERANK.into();
        let miss = || async { Err(ModelError::Timeout) };
        let passages = ["ab", "c"];
        let run = |scores| async move {
            Ok(Rankings {
                scores,
                usage: Usage {
                    model: NVIDIA_RERANK.into(),
                    input_tokens: 4,
                    output_tokens: 0,
                },
            })
        };
        for bad in [vec![1.0], vec![f32::NAN, 0.0]] {
            cache.rerank(&ctx, "q", &passages, run(bad)).await?;
            assert!(cache.rerank(&ctx, "q", &passages, miss()).await.is_err());
        }
        let fresh = cache
            .rerank(&ctx, "q", &passages, run(vec![0.2, 0.8]))
            .await?;
        let warm = cache.rerank(&ctx, "q", &passages, miss()).await?;
        assert_eq!(warm.scores, fresh.scores);
        assert_eq!(warm.usage.input_tokens, 0);
        for changed in [["c", "ab"], ["a", "bc"], ["ab", "d"]] {
            assert!(cache.rerank(&ctx, "q", &changed, miss()).await.is_err());
        }
        assert!(cache.rerank(&ctx, "Q", &passages, miss()).await.is_err());
        ctx.topic_id = Some(TopicId::new(2));
        assert!(cache.rerank(&ctx, "q", &passages, miss()).await.is_err());
        Ok(())
    }

    #[tokio::test]
    async fn stale_or_evicted_vectors_are_never_served() -> Result<(), ModelError> {
        let cache = Queries::default();
        for id in 1..=33 {
            cache.resolve(&query(id), ok()).await?;
        }
        assert!(cache.resolve(&query(1), unavailable()).await.is_err());
        {
            let mut entries = cache.0.lock().expect("test cache");
            assert_eq!(entries.len(), CAPACITY);
            for entry in entries.iter_mut() {
                entry.created -= TTL;
            }
        }
        assert!(cache.resolve(&query(33), unavailable()).await.is_err());
        Ok(())
    }
}
