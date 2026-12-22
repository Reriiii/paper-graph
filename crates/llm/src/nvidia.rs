//! NVIDIA API Catalog. Only fixed endpoints receive the credential.
use crate::traits::{
    CallContext, Embedder, EmbeddingRequest, EmbeddingResponse, GenerationRequest, InputMessage,
    JsonResponse, JsonSchema, LanguageModel, ModelError, ModelInfo, Rankings, TextEvent, Usage,
    check_embeddings,
};
use domain::{
    enums::UsageOperation,
    settings::{NVIDIA_CHAT, NVIDIA_EMBED, NVIDIA_RERANK, NVIDIA_SUPER},
};
use futures::{
    StreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const CHAT: &str = "https://integrate.api.nvidia.com/v1/chat/completions";
const EMBED: &str = "https://integrate.api.nvidia.com/v1/embeddings";
const RANK: &str = "https://ai.api.nvidia.com/v1/retrieval/nvidia/nemotron-3.5-rerank-8b/reranking";

pub struct Nvidia {
    client: reqwest::Client,
    key: Option<reqwest::header::HeaderValue>,
}

fn invalid() -> ModelError {
    ModelError::InvalidResponse {
        reason: "Malformed NVIDIA response".into(),
    }
}
fn unavailable() -> ModelError {
    ModelError::Unavailable {
        reason: "NVIDIA request failed".into(),
    }
}
// The catalog can return HTTP 400 for an unavailable deployment. Never log its body.
fn deployment_status(bytes: &[u8]) -> Option<&'static str> {
    let body: Value = serde_json::from_slice(bytes).ok()?;
    let detail = body.get("detail")?.as_str()?;
    if !detail.starts_with("Function id ") || !detail.contains("function cannot be invoked") {
        return None;
    }
    [
        "DEGRADED",
        "INACTIVE",
        "DISABLED",
        "ERROR",
        "DEPLOYING",
        "DELETED",
    ]
    .into_iter()
    .find(|state| detail.contains(state))
    .or(Some("unavailable"))
}

fn transport(e: reqwest::Error) -> ModelError {
    if e.is_timeout() {
        ModelError::Timeout
    } else {
        unavailable()
    }
}
fn require(model: &str, expected: &str) -> Result<(), ModelError> {
    if model != expected {
        return Err(ModelError::UnknownModel {
            model: model.into(),
        });
    }
    Ok(())
}

impl Nvidia {
    /// # Errors
    /// Rejects invalid credentials or TLS setup.
    pub fn new(key: Option<&str>) -> Result<Self, ModelError> {
        let key = key
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| {
                let mut h = reqwest::header::HeaderValue::from_str(&format!("Bearer {v}"))
                    .map_err(|_| ModelError::Unauthorized)?;
                h.set_sensitive(true);
                Ok::<_, ModelError>(h)
            })
            .transpose()?;
        crate::openai::install_crypto_provider()?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(220))
            .build()
            .map_err(transport)?;
        Ok(Self { client, key })
    }

    async fn post(&self, url: &'static str, body: &Value) -> Result<Vec<u8>, ModelError> {
        self.request(url, Some(body)).await
    }

    async fn request(
        &self,
        url: &'static str,
        body: Option<&Value>,
    ) -> Result<Vec<u8>, ModelError> {
        let key = self.key.as_ref().ok_or(ModelError::MissingApiKey)?;
        let mut retries = 0;
        loop {
            let req = match body {
                Some(value) => self.client.post(url).json(value),
                None => self.client.get(url).timeout(Duration::from_secs(12)),
            };
            let mut r = req
                .header(reqwest::header::AUTHORIZATION, key.clone())
                .send()
                .await
                .map_err(transport)?;
            let status = r.status().as_u16();
            let retry_after = r
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .map(Duration::from_secs);
            match status {
                200 => {}
                401 | 403 => return Err(ModelError::Unauthorized),
                429 | 502..=504 if body.is_some() && retries < 4 => {
                    let delay = retry_after.unwrap_or(Duration::from_secs(4 << retries));
                    if delay > Duration::from_secs(120) {
                        return Err(ModelError::RateLimited { retry_after });
                    }
                    tracing::warn!(status, "Retrying NVIDIA request");
                    tokio::time::sleep(delay).await;
                    retries += 1;
                    continue;
                }
                429 => return Err(ModelError::RateLimited { retry_after }),
                _ => {
                    if status == 400
                        && let Ok(Some(chunk)) = r.chunk().await
                        && let Some(deployment) = deployment_status(&chunk)
                    {
                        tracing::warn!(status, deployment, url, "NVIDIA deployment unavailable");
                        return Err(ModelError::Unavailable {
                            reason: "NVIDIA deployment unavailable. Retry later.".into(),
                        });
                    }
                    tracing::warn!(status, "NVIDIA request rejected");
                    return Err(unavailable());
                }
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = r.chunk().await.map_err(transport)? {
                if bytes.len().saturating_add(chunk.len()) > 4 * 1024 * 1024 {
                    return Err(invalid());
                }
                bytes.extend_from_slice(&chunk);
            }
            return Ok(bytes);
        }
    }

    async fn complete(
        &self,
        request: GenerationRequest,
        format: Option<JsonSchema>,
    ) -> Result<(String, Usage), ModelError> {
        let model = request.context.model;
        if !matches!(model.as_str(), NVIDIA_CHAT | NVIDIA_SUPER) {
            return Err(ModelError::UnknownModel { model });
        }
        let mut messages = vec![json!({"role":"system","content":request.instructions})];
        messages.extend(request.input.into_iter().map(|m| match m {
            InputMessage::User(t) => json!({"role":"user","content":t}),
            InputMessage::Assistant(t) => json!({"role":"assistant","content":t}),
        }));
        let mut body = chat_body(&model, request.context.operation, messages);
        if let Some(s) = format {
            body["response_format"] = json!({"type":"json_schema","json_schema":{"name":s.name,"strict":s.strict,"schema":s.schema}});
        }
        decode_chat(&self.post(CHAT, &body).await?, &model)
    }

    async fn vectors(
        &self,
        req: &EmbeddingRequest,
        role: &str,
    ) -> Result<EmbeddingResponse, ModelError> {
        require(&req.context.model, NVIDIA_EMBED)?;
        let body = json!({"model":NVIDIA_EMBED,"input_type":role,"input":req.inputs,"dimensions":req.dimensions,"encoding_format":"float","truncate":"END"});
        let result: Vectors =
            serde_json::from_slice(&self.post(EMBED, &body).await?).map_err(|_| invalid())?;
        let embeddings = ordered(
            req.inputs.len(),
            result.data.into_iter().map(|v| (v.index, v.embedding)),
        )?;
        if !embeddings.iter().flatten().all(|v| v.is_finite()) {
            return Err(invalid());
        }
        let response = EmbeddingResponse {
            embeddings,
            usage: result.usage.usage(NVIDIA_EMBED),
        };
        check_embeddings(req, &response)?;
        Ok(response)
    }
}

#[derive(Deserialize, Default)]
struct Counts {
    prompt_tokens: u32,
    #[serde(default)]
    completion_tokens: u32,
}
impl Counts {
    fn usage(self, model: &str) -> Usage {
        Usage {
            model: model.into(),
            input_tokens: self.prompt_tokens,
            output_tokens: self.completion_tokens,
        }
    }
}
#[derive(Deserialize)]
struct Vectors {
    data: Vec<Vector>,
    usage: Counts,
}
#[derive(Deserialize)]
struct Vector {
    index: usize,
    embedding: Vec<f32>,
}
#[derive(Deserialize)]
struct Scores {
    rankings: Vec<Score>,
    #[serde(default)]
    usage: Option<Counts>,
}
#[derive(Deserialize)]
struct Score {
    index: usize,
    logit: f32,
}

fn ordered<T>(count: usize, rows: impl Iterator<Item = (usize, T)>) -> Result<Vec<T>, ModelError> {
    let mut slots = Vec::new();
    slots.resize_with(count, || None);
    for (index, item) in rows {
        if slots
            .get_mut(index)
            .ok_or_else(invalid)?
            .replace(item)
            .is_some()
        {
            return Err(invalid());
        }
    }
    slots
        .into_iter()
        .map(|item| item.ok_or_else(invalid))
        .collect()
}
fn chat_body(model: &str, operation: UsageOperation, messages: Vec<Value>) -> Value {
    let mut body = json!({"model":model,"messages":messages,"temperature":0,"max_tokens":8192});
    if model == NVIDIA_SUPER && operation == UsageOperation::Answer {
        body["reasoning_effort"] = json!("low");
    }
    body
}

fn decode_chat(bytes: &[u8], model: &str) -> Result<(String, Usage), ModelError> {
    #[derive(Deserialize)]
    struct Response {
        choices: Vec<Choice>,
        usage: Counts,
    }
    #[derive(Deserialize)]
    struct Choice {
        message: Message,
        finish_reason: String,
    }
    #[derive(Deserialize)]
    struct Message {
        content: String,
    }
    let r: Response = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let choice = r.choices.into_iter().next().ok_or_else(invalid)?;
    if choice.finish_reason != "stop" || choice.message.content.trim().is_empty() {
        return Err(invalid());
    }
    Ok((choice.message.content, r.usage.usage(model)))
}

impl LanguageModel for Nvidia {
    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        stream::once(async move {
            match self.complete(request, None).await {
                Ok((text, usage)) => stream::iter(vec![
                    Ok(TextEvent::Delta(text)),
                    Ok(TextEvent::Completed(usage)),
                ]),
                Err(e) => stream::iter(vec![Err(e)]),
            }
        })
        .flatten()
        .boxed()
    }
    fn generate_json(
        &self,
        request: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        Box::pin(async move {
            let (s, usage) = self.complete(request, Some(schema)).await?;
            Ok(JsonResponse {
                value: serde_json::from_str(&s).map_err(|_| invalid())?,
                usage,
            })
        })
    }
    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        Box::pin(async move {
            #[derive(Deserialize)]
            struct Catalog {
                data: Vec<Entry>,
            }
            #[derive(Deserialize)]
            struct Entry {
                id: String,
            }
            let bytes = self
                .request("https://integrate.api.nvidia.com/v1/models", None)
                .await?;
            let catalog: Catalog = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
            Ok(catalog
                .data
                .into_iter()
                .filter(|v| matches!(v.id.as_str(), NVIDIA_CHAT | NVIDIA_SUPER | NVIDIA_EMBED))
                .map(|v| ModelInfo { id: v.id })
                .collect())
        })
    }
}

impl Embedder for Nvidia {
    fn embed<'a>(
        &'a self,
        req: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(self.vectors(req, "passage"))
    }
    fn embed_query<'a>(
        &'a self,
        req: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(self.vectors(req, "query"))
    }
    fn rerank<'a>(
        &'a self,
        ctx: &'a CallContext,
        query: &'a str,
        passages: &'a [&'a str],
    ) -> BoxFuture<'a, Result<Rankings, ModelError>> {
        Box::pin(async move {
            require(&ctx.model, NVIDIA_RERANK)?;
            let items: Vec<_> = passages.iter().map(|text| json!({"text":text})).collect();
            let body = json!({"model":NVIDIA_RERANK,"query":{"text":query},"passages":items,"truncate":"END"});
            let result: Scores =
                serde_json::from_slice(&self.post(RANK, &body).await?).map_err(|_| invalid())?;
            let scores = ordered(
                passages.len(),
                result.rankings.into_iter().map(|v| (v.index, v.logit)),
            )?;
            if !scores.iter().all(|v| v.is_finite()) {
                return Err(invalid());
            }
            Ok(Rankings {
                scores,
                usage: result.usage.unwrap_or_default().usage(NVIDIA_RERANK),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_only_known_deployment_states() {
        assert_eq!(
            deployment_status(
                br#"{"detail":"Function id 'private': DEGRADED function cannot be invoked"}"#
            ),
            Some("DEGRADED")
        );
        assert_eq!(deployment_status(br#"{"detail":"invalid input"}"#), None);
    }

    #[test]
    fn lower_reasoning_effort_only_for_super_answers() {
        let body = |model, op| chat_body(model, op, vec![]);
        assert_eq!(
            body(NVIDIA_SUPER, UsageOperation::Answer)["reasoning_effort"],
            "low"
        );
        assert!(
            body(NVIDIA_CHAT, UsageOperation::Answer)
                .get("reasoning_effort")
                .is_none()
        );
        assert!(
            body(NVIDIA_SUPER, UsageOperation::Metadata)
                .get("reasoning_effort")
                .is_none()
        );
    }

    #[test]
    fn provider_indices_must_be_a_permutation() -> Result<(), ModelError> {
        assert_eq!(ordered(2, [(1, 9), (0, 5)].into_iter())?, [5, 9]);
        for bad in [vec![(0, 1), (0, 1)], vec![(1, 1)], vec![(0, 1), (2, 1)]] {
            assert!(ordered(2, bad.into_iter()).is_err())
        }
        Ok(())
    }
    #[test]
    fn ignores_reasoning_and_rejects_incomplete_chat() -> Result<(), ModelError> {
        let mut r = json!({"choices":[{"finish_reason":"stop","message":{"content":"result","reasoning":"private"}}],"usage":{"prompt_tokens":4,"completion_tokens":2}});
        assert_eq!(
            decode_chat(r.to_string().as_bytes(), NVIDIA_CHAT)?.0,
            "result"
        );
        r["choices"][0]["finish_reason"] = json!("length");
        assert!(decode_chat(r.to_string().as_bytes(), NVIDIA_CHAT).is_err());
        Ok(())
    }
    #[tokio::test]
    async fn absent_credential_never_sends() -> Result<(), ModelError> {
        assert_eq!(
            Nvidia::new(None)?.post(CHAT, &Value::Null).await,
            Err(ModelError::MissingApiKey)
        );
        Ok(())
    }
}
