//! Short-lived query vectors for one provider client. No answer or passage cache.
use super::{EmbeddingRequest, EmbeddingResponse, ModelError, NVIDIA_EMBED, Timer};
use domain::ids::TopicId;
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
    topic: TopicId,
    query: String,
    vector: Vec<f32>,
    created: Instant,
}

impl Queries {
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
        let matches = |e: &Entry| e.topic == topic && e.query == *query;
        // Never hold a lock across inference. Contention or poisoning is a miss.
        if let Ok(mut entries) = self.0.try_lock() {
            entries.retain(|e| e.created.elapsed() < TTL);
            if let Some(entry) = entries.iter().find(|e| matches(e)) {
                Timer::start("query").finish("cache_hit");
                return Ok(EmbeddingResponse {
                    embeddings: vec![entry.vector.clone()],
                    usage: crate::traits::Usage {
                        model: NVIDIA_EMBED.into(),
                        input_tokens: 0,
                        output_tokens: 0,
                    },
                });
            }
        }

        // The provider validates shape, ordering and finiteness before returning.
        let response = fetch.await?;
        if let [vector] = response.embeddings.as_slice()
            && let Ok(mut entries) = self.0.try_lock()
        {
            entries.retain(|e| !matches(e));
            if entries.len() >= CAPACITY {
                entries.pop_front();
            }
            entries.push_back(Entry {
                topic,
                query: query.clone(),
                vector: vector.clone(),
                created: Instant::now(),
            });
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
