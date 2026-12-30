//! Short-lived, metered model checks. No workspace content is needed.
#[cfg(feature = "ssr")]
use super::library::state;
use super::library::{WireError, json_server};
use domain::error::AppError;
use leptos::{prelude::server, server_fn::codec::Json};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelCheck {
    pub id: String,
    pub status: String,
    pub elapsed_ms: u64,
}

json_server! {
    fn check_chat_model(id: String) -> ModelCheck;
    "check_chat_model" {
        let app = state()?;
        if !app.settings.models.is_nvidia() {
            return Err(AppError::validation("provider", "These models require NVIDIA Chat."));
        }
        let id = probes::candidates().find(|candidate| *candidate == id)
            .ok_or_else(|| AppError::validation("model", "Unknown model."))?;
        Ok(probes::check(&app,id).await)
    }
}

#[cfg(feature = "ssr")]
pub(crate) mod probes {
    use super::ModelCheck;
    use crate::server::AppState;
    use domain::{
        enums::UsageOperation,
        settings::{
            BGE_LARGE, BGE_M3, BGE_RERANK, COHERE_RERANK, ChatEmbedding, ChatModel, ChatReranker,
            KAGGLE_EMBED, KAGGLE_RERANK, NVIDIA_CHAT, NVIDIA_EMBED, NVIDIA_RERANK, NVIDIA_SUPER,
        },
    };
    use futures::{future::BoxFuture, stream::BoxStream};
    use llm::traits::{
        CallContext, Embedder, EmbeddingRequest, EmbeddingResponse, GenerationRequest,
        InputMessage, JsonResponse, JsonSchema, LanguageModel, ModelError, ModelInfo, TextEvent,
        check_embeddings,
    };
    use serde_json::json;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    use tokio::sync::Mutex;
    type Entry = std::sync::Arc<Mutex<Option<(Instant, ModelCheck)>>>;
    #[derive(Default)]
    pub struct Cache {
        checks: Mutex<std::collections::BTreeMap<&'static str, Entry>>,
        approval: Mutex<Option<Approval>>,
    }

    // One exact approval, scoped to the current source revision. Never replay answer text.
    struct Approval {
        expires: Instant,
        request: GenerationRequest,
        schema: JsonSchema,
        source: store::conversations::SourceSnapshot,
    }

    impl Cache {
        async fn entry(&self, id: &'static str) -> Entry {
            self.checks.lock().await.entry(id).or_default().clone()
        }
    }

    // Only ingestion and explicit preparation use this adapter. Query and rerank
    // continue to use the provider's asymmetric encoders directly.
    pub(crate) struct IndexEmbedder {
        pub inner: Arc<dyn Embedder>,
        pub checks: Arc<Cache>,
        pub manual: bool,
    }

    impl Embedder for IndexEmbedder {
        fn embed<'a>(
            &'a self,
            request: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            Box::pin(async move {
                if request.context.model != NVIDIA_EMBED {
                    return self.inner.embed(request).await;
                }
                let entry = self.checks.entry(NVIDIA_EMBED).await;
                let start = Instant::now();
                if !self.manual
                    && entry.lock().await.as_ref().is_some_and(|(until, check)| {
                        *until > start && matches!(check.status.as_str(), "Degraded" | "Timed out")
                    })
                {
                    return Err(ModelError::Unavailable {
                        reason: "NVIDIA indexing temporarily paused.".into(),
                    });
                }
                let call = self.inner.embed(request);
                let result = if self.manual {
                    call.await
                } else {
                    // A stalled batch must not occupy an ingestion slot for the full reader timeout.
                    tokio::time::timeout(Duration::from_secs(15), call)
                        .await
                        .unwrap_or(Err(ModelError::Timeout))
                };
                let status = match &result {
                    Err(ModelError::Unavailable { reason })
                        if reason.starts_with("NVIDIA deployment") =>
                    {
                        "Degraded"
                    }
                    Err(ModelError::Timeout) => "Timed out",
                    Ok(_) if self.manual => {
                        // A successful passage retry allows a fresh query probe.
                        *entry.lock().await = None;
                        return result;
                    }
                    _ => return result,
                };
                *entry.lock().await = Some((
                    Instant::now() + Duration::from_secs(60),
                    ModelCheck {
                        id: NVIDIA_EMBED.into(),
                        status: status.into(),
                        elapsed_ms: start.elapsed().as_millis() as u64,
                    },
                ));
                result
            })
        }
    }

    #[cfg(test)]
    #[tokio::test(start_paused = true)]
    async fn degraded_deployment_pauses_background_only_until_recovery() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        struct Recovering(AtomicUsize);
        impl Embedder for Recovering {
            fn embed<'a>(
                &'a self,
                req: &'a EmbeddingRequest,
            ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                let call = self.0.fetch_add(1, Ordering::SeqCst);
                if call == 3 {
                    return Box::pin(std::future::pending());
                }
                if call == 0 {
                    return Box::pin(async {
                        Err(ModelError::Unavailable {
                            reason: "NVIDIA deployment unavailable. Retry later.".into(),
                        })
                    });
                }
                llm::stub::HashEmbedder.embed(req)
            }
        }
        let inner = Arc::new(Recovering(AtomicUsize::new(0)));
        let mut index = IndexEmbedder {
            inner: inner.clone(),
            checks: Arc::default(),
            manual: false,
        };
        let request = EmbeddingRequest {
            context: CallContext {
                model: NVIDIA_EMBED.into(),
                operation: UsageOperation::Embed,
                topic_id: None,
            },
            inputs: vec!["solar".into()],
            dimensions: 512,
        };
        assert!(index.embed(&request).await.is_err());
        assert!(index.embed(&request).await.is_err());
        assert_eq!(inner.0.load(Ordering::SeqCst), 1);
        index.manual = true;
        assert!(index.embed(&request).await.is_ok());
        index.manual = false;
        assert!(index.embed(&request).await.is_ok());
        assert_eq!(inner.0.load(Ordering::SeqCst), 3);
        let start = tokio::time::Instant::now();
        assert!(matches!(
            index.embed(&request).await,
            Err(ModelError::Timeout)
        ));
        assert_eq!(start.elapsed(), Duration::from_secs(15));
        assert!(index.embed(&request).await.is_err());
        assert_eq!(inner.0.load(Ordering::SeqCst), 4);
    }

    // Actual chat calls can exhaust quotas even after a successful small probe.
    // Only affect future Auto choices. Never replay evidence on another service.
    pub(crate) struct ObservedChat {
        pub source: Option<(store::db::Db, domain::ids::PaperId)>,
        pub model: Arc<dyn LanguageModel>,
        pub checks: Arc<Cache>,
    }

    impl LanguageModel for ObservedChat {
        fn fits_prompt<'a>(&'a self, request: &'a GenerationRequest) -> BoxFuture<'a, bool> {
            self.model.fits_prompt(request)
        }

        fn stream_text(
            &self,
            request: GenerationRequest,
        ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
            self.model.stream_text(request)
        }

        fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
            self.model.list_models()
        }

        fn generate_json(
            &self,
            request: GenerationRequest,
            schema: JsonSchema,
        ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
            Box::pin(async move {
                let id = ChatModel::from_id(&request.context.model).map(ChatModel::id);
                let pending = if schema.name == "review"
                    && request.input_bytes() <= 64 * 1024
                    && let Some((db, paper)) = &self.source
                    && let Some(topic) = request.context.topic_id
                    && let Ok(source) = store::conversations::ConversationRepo::new(db.clone())
                        .source_snapshot(topic, &[*paper])
                        .await
                {
                    let mut previous = self.checks.approval.lock().await;
                    if previous
                        .as_ref()
                        .is_some_and(|a| a.expires <= Instant::now())
                    {
                        *previous = None;
                    }
                    if let Some(a) = previous.as_ref()
                        && a.request == request
                        && a.schema == schema
                        && a.source.same_source(&source, *paper)
                    {
                        tracing::debug!("Reused matching review approval");
                        return Ok(JsonResponse {
                            value: json!({"verdict":"publish","gap":""}),
                            usage: llm::traits::Usage {
                                model: request.context.model,
                                input_tokens: 0,
                                output_tokens: 0,
                            },
                        });
                    }
                    Some((source, request.clone(), schema.clone()))
                } else {
                    None
                };
                let start = Instant::now();
                let result = self.model.generate_json(request, schema).await;
                if let Some((source, request, schema)) = pending
                    && let Ok(response) = &result
                    && response.value == json!({"verdict":"publish","gap":""})
                {
                    *self.checks.approval.lock().await = Some(Approval {
                        source,
                        request,
                        schema,
                        expires: Instant::now() + Duration::from_secs(60),
                    });
                }
                if let Some(id) = id
                    && let Err(error) = &result
                {
                    let (status, wait) = match error {
                        ModelError::RateLimited { retry_after } => {
                            ("Rate limited", retry_after.unwrap_or_default())
                        }
                        ModelError::Unavailable { .. } => ("Unavailable", Duration::ZERO),
                        ModelError::Timeout => ("Timed out", Duration::ZERO),
                        _ => return result,
                    };
                    let check = ModelCheck {
                        id: id.into(),
                        status: status.into(),
                        elapsed_ms: start.elapsed().as_millis() as u64,
                    };
                    let wait = wait.clamp(Duration::from_secs(60), Duration::from_secs(3600));
                    *self.checks.entry(id).await.lock().await =
                        Some((Instant::now() + wait, check));
                }
                result
            })
        }
    }

    pub(super) fn candidates() -> impl Iterator<Item = &'static str> {
        ChatModel::CHOICES
            .into_iter()
            .map(ChatModel::id)
            .chain(ChatEmbedding::CHOICES.map(ChatEmbedding::id))
            .chain(
                ChatReranker::CHOICES
                    .into_iter()
                    .filter_map(ChatReranker::id),
            )
    }

    pub(crate) async fn reader(app: &AppState) -> Result<ChatModel, domain::error::AppError> {
        let mut choices = ChatModel::CHOICES;
        if app.settings.models.nvidia_model == domain::settings::NvidiaModel::Ultra {
            choices.swap(0, 1);
        }
        for m in choices {
            if matches!(m, ChatModel::Gemini | ChatModel::GlmFree)
                || (app.settings.models.free_only
                    && !matches!(m, ChatModel::Super | ChatModel::Ultra))
            {
                continue;
            }
            if check(app, m.id()).await.status == "Active" {
                return Ok(m);
            }
        }
        Err(domain::error::AppError::validation(
            "model",
            "No reader responded. Open the reader menu to check access and budget.",
        ))
    }

    pub(crate) async fn embedding(
        app: &AppState,
        topic: domain::ids::TopicId,
        scope: &[domain::ids::PaperId],
    ) -> Result<ChatEmbedding, domain::error::AppError> {
        let repo = store::passages::PassageRepo::new(app.db.clone());
        for candidate in ChatEmbedding::priority(app.settings.models.uses_bge()) {
            if repo
                .missing_model_count(topic, scope, candidate.id())
                .await?
                == 0
                && check(app, candidate.id()).await.status == "Active"
            {
                return Ok(candidate);
            }
        }
        Ok(if app.settings.models.free_only {
            ChatEmbedding::Sparse
        } else {
            ChatEmbedding::Keyword
        })
    }

    pub(crate) async fn ranking(app: &AppState, embedding: ChatEmbedding) -> ChatReranker {
        if embedding == ChatEmbedding::Sparse {
            return ChatReranker::Local;
        }
        for &candidate in ChatReranker::priority(app.settings.models.uses_bge(), embedding) {
            if let Some(id) = candidate.id()
                && check(app, id).await.status == "Active"
            {
                return candidate;
            }
        }
        if app.settings.models.free_only && embedding != ChatEmbedding::Keyword {
            ChatReranker::Local
        } else {
            ChatReranker::Off
        }
    }

    pub(crate) async fn check(app: &AppState, id: &'static str) -> ModelCheck {
        if app.settings.models.free_only && !domain::settings::free_route(id) {
            return ModelCheck {
                id: id.into(),
                status: "Blocked by free-only mode".into(),
                elapsed_ms: 0,
            };
        }
        let entry = app.model_checks.entry(id).await;
        let mut last = entry.lock().await;
        if let Some((expires, result)) = last.as_ref()
            && Instant::now() < *expires
        {
            return result.clone();
        }
        let start = Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(12), run(app, id)).await;
        let status = match result.unwrap_or(Err(ModelError::Timeout)) {
            Ok(true) => "Active",
            Ok(false)
            | Err(ModelError::InvalidResponse { .. } | ModelError::InvalidOutput { .. }) => {
                "Invalid response"
            }
            Err(ModelError::OutputLimit { .. }) => "Output limit reached",
            Err(ModelError::MissingApiKey) if id.starts_with("kaggle/") => "Not connected",
            Err(ModelError::MissingApiKey) => "Key missing",
            Err(ModelError::Unauthorized) => "Access denied",
            Err(ModelError::BudgetExceeded { .. }) => "Budget reached",
            Err(ModelError::RateLimited { .. }) => "Rate limited",
            Err(ModelError::Timeout) => "Timed out",
            Err(ModelError::Unavailable { reason }) if reason.starts_with("NVIDIA deployment") => {
                "Degraded"
            }
            Err(_) => "Unavailable",
        };
        let result = ModelCheck {
            id: id.into(),
            status: status.into(),
            elapsed_ms: start.elapsed().as_millis() as u64,
        };
        *last = Some((Instant::now() + Duration::from_secs(60), result.clone()));
        result
    }

    async fn run(app: &AppState, id: &str) -> Result<bool, ModelError> {
        if (id == COHERE_RERANK && !app.cohere_key_configured)
            || (matches!(
                id,
                NVIDIA_CHAT | NVIDIA_SUPER | NVIDIA_EMBED | NVIDIA_RERANK
            ) && !app.model_key_configured)
        {
            return Err(ModelError::MissingApiKey);
        }
        let context = CallContext {
            model: id.into(),
            operation: if ChatModel::from_id(id).is_some() {
                UsageOperation::Answer
            } else {
                UsageOperation::Embed
            },
            topic_id: None,
        };
        match id {
            NVIDIA_EMBED | BGE_M3 | BGE_LARGE | KAGGLE_EMBED => {
                let request = EmbeddingRequest {
                    context,
                    inputs: vec!["solar energy".into()],
                    dimensions: store::embedding::dimensions(id),
                };
                let response = app.embedder.embed_query(&request).await?;
                check_embeddings(&request, &response)?;
                let mut values = response.embeddings.iter().flatten();
                Ok(values.clone().all(|n| n.is_finite()) && values.any(|n| *n != 0.0))
            }
            NVIDIA_RERANK | COHERE_RERANK | BGE_RERANK | KAGGLE_RERANK => {
                let scores = app
                    .embedder
                    .rerank(&context, "solar energy", &["Solar panels", "Baking bread"])
                    .await?
                    .scores;
                Ok(scores.len() == 2 && scores.iter().all(|s| s.is_finite()))
            }
            _ => {
                let request = GenerationRequest {
                    context,
                    instructions: "Return a JSON object with ok set to true.".into(),
                    input: vec![InputMessage::User("Health check".into())],
                };
                let schema = JsonSchema {
                    name: "health".into(),
                    strict: true,
                    schema: json!({"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"],"additionalProperties":false}),
                };
                Ok(app.model.generate_json(request, schema).await?.value["ok"] == true)
            }
        }
    }
}
