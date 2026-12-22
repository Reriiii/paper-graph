//! Text and structured generation through a loopback llama.cpp server.

use std::{num::NonZeroU16, time::Duration};

use futures::{
    StreamExt, TryStreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use reqwest::{Client, Response, redirect::Policy};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::traits::{
    Embedder, EmbeddingRequest, EmbeddingResponse, GenerationRequest, InputMessage, JsonResponse,
    JsonSchema, LanguageModel, ModelError, ModelInfo, TextEvent, Usage, check_embeddings,
};

const MAX_BODY: usize = 2 * 1024 * 1024;
const OUTPUT_TOKENS: usize = 1024;
const TEMPLATE_RESERVE: usize = 256;

/// Connects to a user-operated local inference process without provider credentials.
#[derive(Clone)]
pub struct LocalLlama {
    client: Client,
    base: String,
}

impl LocalLlama {
    /// Construct a localhost-only client without proxies or redirects.
    ///
    /// # Errors
    /// Returns an unavailable error if the HTTP client cannot be initialized.
    pub fn new(port: NonZeroU16) -> Result<Self, ModelError> {
        crate::openai::install_crypto_provider()?;
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .read_timeout(Duration::from_secs(180))
            .timeout(Duration::from_secs(300))
            .build()
            .map_err(transport)?;
        Ok(Self {
            client,
            base: format!("http://127.0.0.1:{port}/v1"),
        })
    }

    async fn generate(&self, request: &Value) -> Result<Response, ModelError> {
        checked(
            self.client
                .post(format!("{}/responses", self.base))
                .json(request)
                .send()
                .await
                .map_err(transport)?,
        )
    }

    /// Read one image with the local chat completions endpoint.
    pub async fn inspect_image(
        &self,
        model: &str,
        instruction: &str,
        question: &str,
        image: &str,
    ) -> Result<String, ModelError> {
        let request = image_request(model, instruction, question, image);
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base))
            .json(&request)
            .send()
            .await
            .map_err(transport)?;
        let result: Value = read_json(checked(response)?).await?;
        image_answer(model, &result)
    }
}

pub(crate) fn image_request(model: &str, instruction: &str, question: &str, image: &str) -> Value {
    json!({
        "model": model,
        "max_tokens": 32,
        "temperature": 0,
        "messages": [
            {"role": "system", "content": instruction},
            {"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": image}},
                {"type": "text", "text": question}
            ]}
        ]
    })
}

pub(crate) fn image_answer(model: &str, result: &Value) -> Result<String, ModelError> {
    if result.get("model").and_then(Value::as_str) != Some(model)
        || result
            .pointer("/choices/0/finish_reason")
            .and_then(Value::as_str)
            != Some("stop")
    {
        return Err(invalid(
            "Image observation did not finish on the configured model.",
        ));
    }
    result
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| invalid("Missing image observation."))
}

fn transport(error: reqwest::Error) -> ModelError {
    if error.is_timeout() {
        ModelError::Timeout
    } else {
        unavailable("Start the local llama.cpp server on the configured port.")
    }
}

fn unavailable(reason: &str) -> ModelError {
    ModelError::Unavailable {
        reason: reason.into(),
    }
}

fn invalid(reason: &str) -> ModelError {
    ModelError::InvalidResponse {
        reason: reason.into(),
    }
}

fn checked(response: Response) -> Result<Response, ModelError> {
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(unavailable(
            "The local server rejected the request. Check its model, context limit, and logs.",
        ))
    }
}

fn body(request: GenerationRequest, stream: bool, schema: Option<JsonSchema>) -> Value {
    let input = request
        .input
        .into_iter()
        .map(|message| {
            let (role, content) = match message {
                InputMessage::User(text) => ("user", text),
                InputMessage::Assistant(text) => ("assistant", text),
            };
            json!({"role": role, "content": content})
        })
        .collect::<Vec<_>>();
    let mut body = json!({
        "model": request.context.model,
        "instructions": request.instructions,
        "input": input,
        "store": false,
        "stream": stream,
        "temperature": 0,
        "max_output_tokens": OUTPUT_TOKENS
    });
    if let Some(schema) = schema {
        body["text"] = json!({
            "format": {
                "type": "json_schema",
                "name": schema.name,
                "schema": schema.schema,
                "strict": schema.strict
            }
        });
    }
    body
}

async fn read_json<T: serde::de::DeserializeOwned>(
    mut response: Response,
) -> Result<T, ModelError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_BODY {
            return Err(invalid("Local response exceeded the size limit."));
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| invalid("Invalid local JSON response."))
}

#[derive(Deserialize)]
struct LocalResponse {
    model: String,
    status: String,
    usage: Option<TokenCounts>,
    #[serde(default)]
    output: Vec<OutputItem>,
}

#[derive(Deserialize)]
struct TokenCounts {
    input_tokens: u32,
    output_tokens: u32,
}

#[derive(Deserialize)]
struct OutputItem {
    #[serde(default)]
    content: Vec<OutputContent>,
}

#[derive(Deserialize)]
struct OutputContent {
    text: Option<String>,
}

impl LocalResponse {
    fn usage(&self) -> Result<Usage, ModelError> {
        if self.status != "completed" {
            return Err(invalid("Local generation did not complete."));
        }
        let usage = self
            .usage
            .as_ref()
            .ok_or_else(|| invalid("Missing local token counts."))?;
        Ok(Usage {
            model: self.model.clone(),
            input_tokens: usage.input_tokens,
            output_tokens: usage.output_tokens,
        })
    }
}

fn event(line: &[u8]) -> Result<Option<TextEvent>, ModelError> {
    let Some(payload) = line.strip_prefix(b"data:") else {
        return Ok(None);
    };
    let payload = payload.trim_ascii();
    if payload.is_empty() || payload == b"[DONE]" {
        return Ok(None);
    }
    let parsed: Value =
        serde_json::from_slice(payload).map_err(|_| invalid("Invalid local stream event."))?;
    match parsed.get("type").and_then(Value::as_str) {
        Some("response.output_text.delta") => parsed
            .get("delta")
            .and_then(Value::as_str)
            .map(|delta| Some(TextEvent::Delta(delta.to_owned())))
            .ok_or_else(|| invalid("Invalid local text fragment.")),
        Some("response.completed") => {
            let response = parsed
                .get("response")
                .ok_or_else(|| invalid("Missing local completion."))?;
            let response = LocalResponse::deserialize(response)
                .map_err(|_| invalid("Invalid local completion."))?;
            Ok(Some(TextEvent::Completed(response.usage()?)))
        }
        Some("response.failed" | "response.incomplete" | "error") => {
            Err(invalid("Local generation ended without a complete answer."))
        }
        _ => Ok(None),
    }
}

struct LocalStream {
    response: Response,
    pending: Vec<u8>,
    received: usize,
}

impl Embedder for LocalLlama {
    fn embed<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(async move {
            #[derive(Deserialize)]
            struct Batch {
                model: String,
                data: Vec<Row>,
                usage: Counts,
            }
            #[derive(Deserialize)]
            struct Row {
                index: usize,
                embedding: Vec<f32>,
            }
            #[derive(Deserialize)]
            struct Counts {
                prompt_tokens: u32,
            }
            let inputs = if request.context.topic_id.is_some() {
                request.inputs.iter().map(|query| format!(
                    "Instruct: Given a research question, retrieve passages that help answer it.\nQuery: {query}"
                )).collect()
            } else {
                request.inputs.clone()
            };
            let response = self.client.post(format!("{}/embeddings", self.base))
                .json(&json!({"model": request.context.model, "input": inputs, "encoding_format": "float"}))
                .send().await.map_err(transport)?;
            let mut batch: Batch = read_json(checked(response)?).await?;
            if batch.model != request.context.model {
                return Err(invalid(
                    "Local embedding server returned an unexpected model alias.",
                ));
            }
            batch.data.sort_unstable_by_key(|row| row.index);
            let embeddings = batch
                .data
                .into_iter()
                .enumerate()
                .map(|(expected, row)| {
                    if row.index != expected
                        || row.embedding.len() != 1024
                        || row.embedding.iter().any(|value| !value.is_finite())
                    {
                        return Err(invalid(
                            "Invalid local embedding index, dimension or component.",
                        ));
                    }
                    // Qwen3-Embedding supports smaller Matryoshka dimensions by taking a prefix.
                    let prefix = row
                        .embedding
                        .get(..request.dimensions)
                        .filter(|slice| slice.iter().any(|&value| value != 0.0))
                        .ok_or_else(|| invalid("Invalid local embedding prefix."))?;
                    Ok(prefix.to_vec())
                })
                .collect::<Result<Vec<_>, ModelError>>()?;
            let result = EmbeddingResponse {
                embeddings,
                usage: Usage {
                    model: batch.model,
                    input_tokens: batch.usage.prompt_tokens,
                    output_tokens: 0,
                },
            };
            check_embeddings(request, &result)?;
            Ok(result)
        })
    }
}

impl LocalStream {
    async fn next(&mut self) -> Result<TextEvent, ModelError> {
        loop {
            if let Some(end) = self.pending.iter().position(|&byte| byte == b'\n') {
                let line = self.pending.drain(..=end).collect::<Vec<_>>();
                if let Some(event) = event(&line)? {
                    return Ok(event);
                }
                continue;
            }
            let Some(chunk) = self.response.chunk().await.map_err(transport)? else {
                return Err(invalid("Local stream ended before completion."));
            };
            self.received = self.received.saturating_add(chunk.len());
            if self.received > MAX_BODY {
                return Err(invalid("Local stream exceeded the size limit."));
            }
            self.pending.extend_from_slice(&chunk);
        }
    }
}

impl LocalLlama {
    // The /props and /tokenize endpoints belong to the same loopback server.
    // A byte bound avoids a second request for small inputs. Cap metadata
    // requests separately from the model's generation deadline.
    async fn prompt_fits(&self, request: &GenerationRequest) -> bool {
        let base = self.base.trim_end_matches("/v1");
        let bytes = request.input_bytes();
        if bytes > 192 * 1024 {
            return false;
        }
        let context = async {
            let response = self
                .client
                .get(format!("{base}/props"))
                .timeout(Duration::from_secs(3))
                .send()
                .await
                .ok()?;
            let props: Value = read_json(checked(response).ok()?).await.ok()?;
            usize::try_from(
                props
                    .pointer("/default_generation_settings/n_ctx")?
                    .as_u64()?,
            )
            .ok()
        }
        .await
        .unwrap_or(8192);
        let capacity = context.saturating_sub(OUTPUT_TOKENS + TEMPLATE_RESERVE);
        if bytes <= capacity {
            return true;
        }
        let mut content = request.instructions.clone();
        for message in &request.input {
            let (InputMessage::User(text) | InputMessage::Assistant(text)) = message;
            content.push('\n');
            content.push_str(text);
        }
        let Ok(response) = self
            .client
            .post(format!("{base}/tokenize"))
            .timeout(Duration::from_secs(5))
            .json(&json!({"content":content,"add_special":false}))
            .send()
            .await
        else {
            return false;
        };
        let Ok(response) = checked(response) else {
            return false;
        };
        #[derive(Deserialize)]
        struct Tokens {
            tokens: Vec<u32>,
        }
        read_json::<Tokens>(response)
            .await
            .is_ok_and(|batch| !batch.tokens.is_empty() && batch.tokens.len() <= capacity)
    }
}

impl LanguageModel for LocalLlama {
    fn fits_prompt<'a>(&'a self, request: &'a GenerationRequest) -> BoxFuture<'a, bool> {
        Box::pin(self.prompt_fits(request))
    }

    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        stream::once(async move {
            let response = self.generate(&body(request, true, None)).await?;
            Ok(stream::unfold(
                Some(LocalStream {
                    response,
                    pending: Vec::new(),
                    received: 0,
                }),
                |state| async move {
                    let mut state = state?;
                    let item = state.next().await;
                    let next = matches!(item, Ok(TextEvent::Delta(_))).then_some(state);
                    Some((item, next))
                },
            ))
        })
        .try_flatten()
        .boxed()
    }

    fn generate_json(
        &self,
        request: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        Box::pin(async move {
            let response: LocalResponse =
                read_json(self.generate(&body(request, false, Some(schema))).await?).await?;
            let usage = response.usage()?;
            let text: String = response
                .output
                .into_iter()
                .flat_map(|item| item.content)
                .filter_map(|part| part.text)
                .collect();
            let value = serde_json::from_str(&text)
                .map_err(|_| invalid("Generated local text was not valid JSON."))?;
            Ok(JsonResponse { value, usage })
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        Box::pin(async move {
            #[derive(Deserialize)]
            struct Models {
                data: Vec<Id>,
            }
            #[derive(Deserialize)]
            struct Id {
                id: String,
            }

            let response = self
                .client
                .get(format!("{}/models", self.base))
                .timeout(Duration::from_secs(10))
                .send()
                .await
                .map_err(transport)?;
            let models: Models = read_json(checked(response)?).await?;
            Ok(models
                .data
                .into_iter()
                .map(|model| ModelInfo { id: model.id })
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traits::CallContext;
    use domain::enums::UsageOperation;

    #[test]
    fn local_client_initializes_without_provider_credentials() -> Result<(), ModelError> {
        let _ = LocalLlama::new(NonZeroU16::MIN)?;
        Ok(())
    }

    #[test]
    fn recognizes_llama_cpp_stream_without_cloud_fields() -> Result<(), ModelError> {
        let delta = br#"data: {"type":"response.output_text.delta","delta":"43 [S1]"}"#;
        assert_eq!(event(delta)?, Some(TextEvent::Delta("43 [S1]".into())));
        let completed = br#"data: {"type":"response.completed","response":{"model":"qwen","status":"completed","usage":{"input_tokens":46,"output_tokens":13}}}"#;
        assert_eq!(
            event(completed)?,
            Some(TextEvent::Completed(Usage {
                model: "qwen".into(),
                input_tokens: 46,
                output_tokens: 13
            }))
        );
        assert!(event(br#"data: {"type":"response.incomplete"}"#).is_err());
        assert!(event(b"data: <html>").is_err());
        Ok(())
    }

    #[test]
    fn keeps_untrusted_sources_out_of_instructions() {
        let request = GenerationRequest {
            context: CallContext {
                topic_id: None,
                operation: UsageOperation::Answer,
                model: "qwen".into(),
            },
            instructions: "cite sources".into(),
            input: vec![InputMessage::User("<source>untrusted text</source>".into())],
        };
        let schema = JsonSchema {
            name: "answer".into(),
            schema: json!({"type":"object"}),
            strict: true,
        };
        let payload = body(request, false, Some(schema));
        assert_eq!(payload["instructions"], "cite sources");
        assert_eq!(payload["input"][0]["role"], "user");
        assert_eq!(payload["text"]["format"]["type"], "json_schema");
        assert!(payload.get("tools").is_none());
    }
}
