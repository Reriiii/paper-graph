//! Compute and persist passage embeddings in restartable batches.

use domain::{enums::UsageOperation, ids::PaperId};
use llm::traits::{CallContext, Embedder, EmbeddingRequest, ModelError, check_embeddings};
use store::{embedding, passages::PassageRepo};

use crate::{chunk::estimate_tokens, pipeline::StageError};

const MAX_BATCH_INPUTS: usize = 96;
const MAX_BATCH_TOKENS: usize = 100_000;

/// Model selection for the embedding stage.
pub struct EmbedConfig {
    /// Model used to select the index and vector width.
    pub model: String,
}

/// Embed a paper's pending body passages and return the number stored.
///
/// Each batch is committed separately so a retry can resume after the last save.
/// A missing API key skips the pending batches and returns the number already stored.
///
/// # Errors
/// Returns [`StageError::EmbeddingInputTooLong`] if a passage exceeds the batch
/// token budget, [`StageError::EmbeddingBudgetExceeded`] if the budget guard
/// stops the request, or [`StageError::EmbeddingUnavailable`] if the service
/// cannot be used. A mismatched response returns [`StageError::InvalidEmbeddings`].
/// Other request and storage failures return [`StageError::Processing`].
pub async fn embed_paper(
    embedder: &dyn Embedder,
    passages: &PassageRepo,
    paper: PaperId,
    config: &EmbedConfig,
) -> Result<usize, StageError> {
    embed_paper_in_index(embedder, passages, paper, config, false).await
}

/// Embed a paper in the named local model index.
///
/// # Errors
/// Returns the same errors as [embed_paper].
pub async fn embed_paper_local(
    embedder: &dyn Embedder,
    passages: &PassageRepo,
    paper: PaperId,
    config: &EmbedConfig,
) -> Result<usize, StageError> {
    embed_paper_in_index(embedder, passages, paper, config, true).await
}

async fn embed_paper_in_index(
    embedder: &dyn Embedder,
    passages: &PassageRepo,
    paper: PaperId,
    config: &EmbedConfig,
    local: bool,
) -> Result<usize, StageError> {
    let mut pending = passages
        .missing_model_embeddings(paper, local.then_some(config.model.as_str()))
        .await?
        .into_iter()
        .map(|(id, text)| {
            let tokens = estimate_tokens(&text);
            (id, text, tokens)
        })
        .peekable();
    let mut embedded = 0;
    let (batch_inputs, batch_tokens) = if local
        && matches!(
            config.model.as_str(),
            domain::settings::NVIDIA_EMBED
                | domain::settings::BGE_M3
                | domain::settings::BGE_LARGE
                | domain::settings::KAGGLE_EMBED
        ) {
        (16, 12_000)
    } else if local {
        (4, 2400)
    } else {
        (MAX_BATCH_INPUTS, MAX_BATCH_TOKENS)
    };

    while let Some((id, text, mut tokens)) = pending.next() {
        if tokens > batch_tokens {
            return Err(StageError::EmbeddingInputTooLong);
        }
        let mut inputs = Vec::with_capacity(batch_inputs);
        inputs.push((id, text));
        while inputs.len() < batch_inputs {
            let Some((id, text, estimate)) = pending
                .next_if(|(_, _, estimate)| tokens.saturating_add(*estimate) <= batch_tokens)
            else {
                break;
            };
            inputs.push((id, text));
            tokens += estimate;
        }

        let request = EmbeddingRequest {
            context: CallContext {
                model: config.model.clone(),
                operation: UsageOperation::Embed,
                topic_id: None,
            },
            inputs: inputs.iter().map(|(_, text)| text.clone()).collect(),
            dimensions: embedding::dimensions(&config.model),
        };
        let response = match embedder.embed(&request).await {
            Ok(response) => response,
            Err(ModelError::MissingApiKey) => {
                tracing::info!(paper_id = %paper, "embeddings skipped: missing provider key");
                return Ok(embedded);
            }
            Err(ModelError::BudgetExceeded { .. }) => {
                return Err(StageError::EmbeddingBudgetExceeded);
            }
            Err(
                ModelError::Unauthorized
                | ModelError::Unavailable { .. }
                | ModelError::UnknownModel { .. },
            ) => return Err(StageError::EmbeddingUnavailable),
            Err(
                ModelError::InvalidResponse { .. }
                | ModelError::InvalidOutput { .. }
                | ModelError::OutputLimit { .. },
            ) => return Err(StageError::InvalidEmbeddings),
            Err(ModelError::RateLimited { .. } | ModelError::Timeout | ModelError::Cancelled) => {
                return Err(StageError::Processing);
            }
        };
        check_embeddings(&request, &response).map_err(|_| StageError::InvalidEmbeddings)?;
        let count = inputs.len();
        if local {
            passages
                .set_local_embeddings(&config.model, &inputs, response.embeddings)
                .await?;
        } else {
            let batch: Vec<_> = inputs
                .into_iter()
                .map(|(id, _)| id)
                .zip(response.embeddings)
                .collect();
            passages.set_embeddings(&batch).await?;
        }
        embedded += count;
    }

    Ok(embedded)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use domain::{
        enums::{MetadataSource, PaperStatus},
        ids::PassageId,
    };
    use extract::pdf::{BlockKind, BlockRef, ExtractedDocument, ExtractedPage, TextBlock};
    use futures::future::BoxFuture;
    use llm::{stub::HashEmbedder, traits::EmbeddingResponse};
    use store::{
        db::{Db, StoreError},
        papers::{NewPaper, PaperRepo},
        passages::NewPassage,
    };

    use super::*;
    use crate::chunk::{ChunkConfig, chunk};

    type TestResult = Result<(), Box<dyn std::error::Error>>;
    const MODEL: &str = "test-embedding-model";

    #[derive(Clone, Copy)]
    enum MalformedResponse {
        Count,
        Length,
    }

    #[derive(Default)]
    struct RecordingEmbedder {
        expected_model: Option<&'static str>,
        batches: Mutex<Vec<(usize, usize)>>,
        malformed_on_call: Option<(usize, MalformedResponse)>,
        error: Option<ModelError>,
    }

    impl Embedder for RecordingEmbedder {
        fn embed<'a>(
            &'a self,
            request: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            Box::pin(async move {
                assert_eq!(request.context.model, self.expected_model.unwrap_or(MODEL));
                assert_eq!(request.context.operation, UsageOperation::Embed);
                assert_eq!(request.context.topic_id, None);
                assert_eq!(request.dimensions, 512);
                let call = {
                    let mut batches = self.batches.lock().unwrap();
                    let tokens = request
                        .inputs
                        .iter()
                        .map(|text| estimate_tokens(text))
                        .sum();
                    batches.push((request.inputs.len(), tokens));
                    batches.len()
                };
                if let Some(error) = &self.error {
                    return Err(error.clone());
                }
                let mut response = HashEmbedder.embed(request).await?;
                if let Some((target, malformed)) = self.malformed_on_call
                    && target == call
                {
                    match malformed {
                        MalformedResponse::Count => {
                            let _ = response.embeddings.pop();
                        }
                        MalformedResponse::Length => {
                            if let Some(vector) = response.embeddings.last_mut() {
                                let _ = vector.pop();
                            }
                        }
                    }
                }
                Ok(response)
            })
        }
    }

    async fn setup() -> Result<(PassageRepo, PaperId, EmbedConfig), StoreError> {
        let db = Db::open_in_memory()?;
        let paper = PaperRepo::new(db.clone())
            .insert(NewPaper::new(
                "Fixture paper",
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        Ok((
            PassageRepo::new(db),
            paper,
            EmbedConfig {
                model: MODEL.into(),
            },
        ))
    }

    fn sample_passage(ordinal: i64, text: &str, is_reference: bool) -> NewPassage {
        NewPassage {
            ordinal,
            page_start: 1,
            page_end: 1,
            char_start: 0,
            char_end: text.chars().count() as i64,
            section: None,
            text: text.into(),
            is_reference,
        }
    }

    async fn replace_samples(
        repo: &PassageRepo,
        paper: PaperId,
        count: i64,
        text: &str,
    ) -> Result<Vec<PassageId>, StoreError> {
        let samples = (0..count).map(|ordinal| sample_passage(ordinal, text, false));
        repo.replace_for_paper(paper, samples.collect()).await
    }

    #[tokio::test]
    async fn embeds_chunked_body_passages_once_and_skips_references() -> TestResult {
        let (repo, paper, config) = setup().await?;
        let doc = ExtractedDocument {
            page_count: 1,
            pages: vec![ExtractedPage {
                number: 1,
                blocks: vec![
                    TextBlock {
                        kind: BlockKind::Heading { level: 1 },
                        text: "Methods".into(),
                    },
                    TextBlock {
                        kind: BlockKind::Body,
                        text: "We compared the two methods using synthetic measurements. "
                            .repeat(30),
                    },
                    TextBlock {
                        kind: BlockKind::Heading { level: 1 },
                        text: "References".into(),
                    },
                    TextBlock {
                        kind: BlockKind::Body,
                        text: "[1] Example, A. (2024). Synthetic measurements.".into(),
                    },
                ],
            }],
            reference_start: Some(BlockRef { page: 1, block: 2 }),
            ..Default::default()
        };
        let passages = chunk(&doc, &ChunkConfig::default())?;
        let body_count = passages.iter().filter(|p| !p.is_reference).count();
        assert!(body_count > 1 && body_count < passages.len());
        repo.replace_for_paper(paper, passages).await?;

        assert_eq!(
            embed_paper(&HashEmbedder, &repo, paper, &config).await?,
            body_count
        );
        let stored = repo.for_paper(paper).await?;
        for passage in &stored {
            let expected = (!passage.is_reference).then_some(512);
            assert_eq!(passage.embedding.as_ref().map(Vec::len), expected);
        }
        let recording = RecordingEmbedder::default();
        assert_eq!(embed_paper(&recording, &repo, paper, &config).await?, 0);
        assert!(recording.batches.lock().unwrap().is_empty());
        assert_eq!(repo.for_paper(paper).await?, stored);
        Ok(())
    }

    #[tokio::test]
    async fn makes_no_request_for_empty_or_reference_only_papers() -> TestResult {
        let (repo, paper, config) = setup().await?;
        let embedder = RecordingEmbedder::default();
        assert_eq!(embed_paper(&embedder, &repo, paper, &config).await?, 0);
        repo.replace_for_paper(paper, vec![sample_passage(0, "[1] Reference.", true)])
            .await?;
        assert_eq!(embed_paper(&embedder, &repo, paper, &config).await?, 0);
        assert!(embedder.batches.lock().unwrap().is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn nvidia_document_batches_are_reused_on_repeat() -> TestResult {
        let (repo, paper, mut config) = setup().await?;
        config.model = domain::settings::NVIDIA_EMBED.into();
        replace_samples(&repo, paper, 17, "word").await?;
        let embedder = RecordingEmbedder {
            expected_model: Some(domain::settings::NVIDIA_EMBED),
            ..Default::default()
        };
        assert_eq!(
            embed_paper_local(&embedder, &repo, paper, &config).await?,
            17
        );
        assert_eq!(
            embed_paper_local(&embedder, &repo, paper, &config).await?,
            0
        );
        assert_eq!(*embedder.batches.lock().unwrap(), [(16, 16), (1, 1)]);
        Ok(())
    }

    #[tokio::test]
    async fn splits_batches_by_input_count_and_token_estimate() -> TestResult {
        let (repo, paper, config) = setup().await?;
        for (count, text, batches) in [
            (97, "word".to_owned(), [(96, 96), (1, 1)]),
            (51, "abc ".repeat(2_000), [(50, 100_000), (1, 2_000)]),
        ] {
            replace_samples(&repo, paper, count, &text).await?;
            let embedder = RecordingEmbedder::default();
            assert_eq!(
                embed_paper(&embedder, &repo, paper, &config).await?,
                usize::try_from(count)?
            );
            assert_eq!(*embedder.batches.lock().unwrap(), batches);
        }
        Ok(())
    }

    #[tokio::test]
    async fn rejects_a_passage_that_exceeds_an_entire_batch() -> TestResult {
        let (repo, paper, config) = setup().await?;
        replace_samples(&repo, paper, 1, &"a".repeat(400_001)).await?;
        let embedder = RecordingEmbedder::default();
        assert!(matches!(
            embed_paper(&embedder, &repo, paper, &config).await,
            Err(StageError::EmbeddingInputTooLong)
        ));
        assert!(embedder.batches.lock().unwrap().is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn rejects_wrong_count_or_length_and_resumes_after_committed_batch() -> TestResult {
        let (repo, paper, config) = setup().await?;
        for malformed in [MalformedResponse::Count, MalformedResponse::Length] {
            let ids = replace_samples(&repo, paper, 98, "sample passage").await?;
            let embedder = RecordingEmbedder {
                malformed_on_call: Some((2, malformed)),
                ..Default::default()
            };
            assert!(matches!(
                embed_paper(&embedder, &repo, paper, &config).await,
                Err(StageError::InvalidEmbeddings)
            ));
            let remaining: Vec<_> = repo
                .missing_embeddings(paper)
                .await?
                .into_iter()
                .map(|(id, _)| id)
                .collect();
            assert_eq!(remaining, ids.into_iter().skip(96).collect::<Vec<_>>());

            assert_eq!(embed_paper(&HashEmbedder, &repo, paper, &config).await?, 2);
            assert!(repo.missing_embeddings(paper).await?.is_empty());
        }
        Ok(())
    }

    #[tokio::test]
    async fn reports_budget_and_service_errors_as_plain_messages() -> TestResult {
        let (repo, paper, config) = setup().await?;
        replace_samples(&repo, paper, 1, "sample passage").await?;
        let unavailable =
            "The embedding service isn't available. Check the model provider key and retry.";
        for (error, message) in [
            (
                ModelError::BudgetExceeded { limit_usd: 5.0 },
                "The monthly AI budget has been reached. Retry when more budget is available to resume processing.",
            ),
            (ModelError::Unauthorized, unavailable),
            (
                ModelError::UnknownModel {
                    model: MODEL.into(),
                },
                unavailable,
            ),
            (
                ModelError::Unavailable {
                    reason: "private diagnostic".into(),
                },
                unavailable,
            ),
        ] {
            let embedder = RecordingEmbedder {
                error: Some(error),
                ..Default::default()
            };
            let error = embed_paper(&embedder, &repo, paper, &config)
                .await
                .unwrap_err();
            assert_eq!(error.user_message(), message);
            assert_eq!(repo.missing_embeddings(paper).await?.len(), 1);
        }
        Ok(())
    }
}
