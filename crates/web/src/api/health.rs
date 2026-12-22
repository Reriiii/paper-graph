//! Explicit, metered chat model checks. No workspace content is needed.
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
    fn check_chat_models() -> Vec<ModelCheck>;
    "check_chat_models" {
        let app = state()?;
        if !app.settings.models.is_nvidia() {
            return Err(AppError::validation("provider", "These models require NVIDIA Chat."));
        }
        Ok(probes::check(&app).await)
    }
}

#[cfg(feature = "ssr")]
mod probes {
    use super::ModelCheck;
    use crate::server::AppState;
    use domain::{
        enums::UsageOperation,
        settings::{BGE_M3, COHERE_RERANK, NVIDIA_EMBED, NVIDIA_RERANK, NvidiaModel},
    };
    use llm::traits::{
        CallContext, EmbeddingRequest, GenerationRequest, InputMessage, JsonSchema, ModelError,
        check_embeddings,
    };
    use serde_json::json;
    use std::time::{Duration, Instant};

    pub(super) async fn check(app: &AppState) -> Vec<ModelCheck> {
        let ids = NvidiaModel::CHOICES
            .into_iter()
            .map(NvidiaModel::id)
            .chain([NVIDIA_EMBED, BGE_M3, NVIDIA_RERANK, COHERE_RERANK]);
        futures::future::join_all(ids.map(|id| async move {
            let start = Instant::now();
            let result = tokio::time::timeout(Duration::from_secs(20), run(app, id)).await;
            let status = match result.unwrap_or(Err(ModelError::Timeout)) {
                Ok(true) => "Active",
                Ok(false) | Err(ModelError::InvalidResponse { .. }) => "Invalid response",
                Err(ModelError::MissingApiKey) => "Key missing",
                Err(ModelError::Unauthorized) => "Access denied",
                Err(ModelError::BudgetExceeded { .. }) => "Budget reached",
                Err(ModelError::RateLimited { .. }) => "Rate limited",
                Err(ModelError::Timeout) => "Timed out",
                Err(ModelError::Unavailable { reason })
                    if reason.starts_with("NVIDIA deployment") =>
                {
                    "Degraded"
                }
                Err(_) => "Unavailable",
            };
            ModelCheck {
                id: id.into(),
                status: status.into(),
                elapsed_ms: start.elapsed().as_millis() as u64,
            }
        }))
        .await
    }

    async fn run(app: &AppState, id: &str) -> Result<bool, ModelError> {
        if (id == COHERE_RERANK && !app.cohere_key_configured)
            || (!matches!(id, COHERE_RERANK | BGE_M3) && !app.model_key_configured)
        {
            return Err(ModelError::MissingApiKey);
        }
        let context = CallContext {
            model: id.into(),
            operation: if NvidiaModel::from_id(id).is_some() {
                UsageOperation::Answer
            } else {
                UsageOperation::Embed
            },
            topic_id: None,
        };
        match id {
            NVIDIA_EMBED | BGE_M3 => {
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
            NVIDIA_RERANK | COHERE_RERANK => {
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
