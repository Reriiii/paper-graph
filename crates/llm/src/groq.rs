//! Request-limited Groq generation for benchmark runs.

use crate::traits::{
    GenerationRequest, InputMessage, JsonResponse, JsonSchema, LanguageModel, ModelError,
    ModelInfo, TextEvent, Usage,
};
use futures::{
    StreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    sync::atomic::{AtomicU64, AtomicUsize, Ordering},
    time::Duration,
};

pub const MODEL: &str = "openai/gpt-oss-120b";
const ENDPOINT: &str = "https://api.groq.com/openai/v1/chat/completions";

pub struct Groq {
    client: reqwest::Client,
    key: reqwest::header::HeaderValue,
    remaining: AtomicUsize,
    input_tokens: AtomicU64,
    output_tokens: AtomicU64,
}

fn unavailable(reason: &str) -> ModelError {
    ModelError::Unavailable {
        reason: reason.into(),
    }
}

fn invalid() -> ModelError {
    ModelError::InvalidResponse {
        reason: "Invalid or incomplete Groq completion".into(),
    }
}

impl Groq {
    /// # Errors
    /// Returns an error for missing or invalid credentials or HTTP client setup failure.
    pub fn new(key: &str, limit: usize) -> Result<Self, ModelError> {
        if key.trim().is_empty() {
            return Err(ModelError::MissingApiKey);
        }
        let mut key = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", key.trim()))
            .map_err(|_| ModelError::Unauthorized)?;
        key.set_sensitive(true);
        crate::openai::install_crypto_provider()?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|_| unavailable("Could not initialize Groq HTTP client"))?;
        Ok(Self {
            client,
            key,
            remaining: AtomicUsize::new(limit),
            input_tokens: AtomicU64::new(0),
            output_tokens: AtomicU64::new(0),
        })
    }

    #[must_use]
    pub fn remaining(&self) -> usize {
        self.remaining.load(Ordering::Relaxed)
    }

    /// Returns the prompt and completion tokens from accepted responses.
    #[must_use]
    pub fn token_usage(&self) -> (u64, u64) {
        (
            self.input_tokens.load(Ordering::Relaxed),
            self.output_tokens.load(Ordering::Relaxed),
        )
    }

    fn reserve(&self) -> Result<(), ModelError> {
        self.remaining
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .map(|_| ())
            .map_err(|_| unavailable("Groq request limit exhausted"))
    }

    async fn complete(&self, request: GenerationRequest) -> Result<(String, Usage), ModelError> {
        if request.context.model != MODEL {
            return Err(ModelError::UnknownModel {
                model: request.context.model,
            });
        }
        self.reserve()?;
        let mut response = self
            .client
            .post(ENDPOINT)
            .header(reqwest::header::AUTHORIZATION, self.key.clone())
            .json(&body(request))
            .send()
            .await
            .map_err(transport)?;
        match response.status().as_u16() {
            200 => {}
            401 | 403 => return Err(ModelError::Unauthorized),
            429 => return Err(ModelError::RateLimited { retry_after: None }),
            _ => return Err(unavailable("Groq rejected the completion request")),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if bytes.len().saturating_add(chunk.len()) > 256 * 1024 {
                return Err(invalid());
            }
            bytes.extend_from_slice(&chunk);
        }
        let (text, usage) = decode(&bytes)?;
        self.input_tokens
            .fetch_add(u64::from(usage.input_tokens), Ordering::Relaxed);
        self.output_tokens
            .fetch_add(u64::from(usage.output_tokens), Ordering::Relaxed);
        Ok((text, usage))
    }
}

fn transport(error: reqwest::Error) -> ModelError {
    if error.is_timeout() {
        ModelError::Timeout
    } else {
        unavailable("Groq transport failed")
    }
}

fn body(request: GenerationRequest) -> Value {
    let mut messages = vec![json!({"role": "system", "content": request.instructions})];
    messages.extend(request.input.into_iter().map(|m| match m {
        InputMessage::User(text) => json!({"role": "user", "content": text}),
        InputMessage::Assistant(text) => json!({"role": "assistant", "content": text}),
    }));
    json!({"model": MODEL, "messages": messages, "reasoning_effort": "low",
        "include_reasoning": false, "temperature": 0, "max_completion_tokens": 2048})
}

#[derive(Deserialize)]
struct Completion {
    model: String,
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
    content: Option<String>,
}
#[derive(Deserialize)]
struct Counts {
    prompt_tokens: u32,
    completion_tokens: u32,
}

fn decode(bytes: &[u8]) -> Result<(String, Usage), ModelError> {
    let response: Completion = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let choice = response.choices.into_iter().next().ok_or_else(invalid)?;
    let content = choice
        .message
        .content
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(invalid)?;
    if choice.finish_reason != "stop" {
        return Err(invalid());
    }
    Ok((
        content,
        Usage {
            model: response.model,
            input_tokens: response.usage.prompt_tokens,
            output_tokens: response.usage.completion_tokens,
        },
    ))
}

impl LanguageModel for Groq {
    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        stream::once(async move {
            match self.complete(request).await {
                Ok((text, usage)) => stream::iter(vec![
                    Ok(TextEvent::Delta(text)),
                    Ok(TextEvent::Completed(usage)),
                ]),
                Err(error) => stream::iter(vec![Err(error)]),
            }
        })
        .flatten()
        .boxed()
    }

    fn generate_json(
        &self,
        _: GenerationRequest,
        _: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        Box::pin(async {
            Err(unavailable(
                "This Groq benchmark adapter supports text answers only",
            ))
        })
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        Box::pin(async { Ok(vec![ModelInfo { id: MODEL.into() }]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groq_retains_answer_and_usage_and_rejects_truncation() -> Result<(), ModelError> {
        let mut response = json!({"model": MODEL, "choices": [{"finish_reason":"stop",
            "message":{"content":"Answer [S1]", "reasoning":"hidden"}}],
            "usage":{"prompt_tokens":10,"completion_tokens":20}});
        let (answer, usage) = decode(response.to_string().as_bytes())?;
        assert_eq!(answer, "Answer [S1]");
        assert_eq!((usage.input_tokens, usage.output_tokens), (10, 20));
        response["choices"][0]["finish_reason"] = json!("length");
        assert!(decode(response.to_string().as_bytes()).is_err());
        Ok(())
    }

    #[test]
    fn quota_is_used_before_sending_and_stops_at_zero() -> Result<(), ModelError> {
        let client = Groq::new("fixture-key", 1)?;
        client.reserve()?;
        assert!(client.reserve().is_err());
        assert_eq!(client.remaining(), 0);
        Ok(())
    }
}
