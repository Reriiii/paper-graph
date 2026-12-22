//! Cloudflare Workers AI embeddings and Cohere ranking for scoped candidates.
use crate::traits::{
    CallContext, Embedder, EmbeddingRequest, EmbeddingResponse, ModelError, Rankings, Usage,
    check_embeddings,
};
use domain::settings::{BGE_LARGE, BGE_M3, BGE_RERANK, COHERE_RERANK};
use futures::future::BoxFuture;
use reqwest::header::{AUTHORIZATION, HeaderValue};
use serde::Deserialize;
use serde_json::json;
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

const DEADLINE: Duration = Duration::from_secs(35);
const MAX_RESPONSE: usize = 2 * 1024 * 1024;

/// Uses the installed cf profile. Only the fixed Cohere endpoint receives the key.
pub struct BgeCohere {
    client: reqwest::Client,
    key: Option<HeaderValue>,
}

fn invalid() -> ModelError {
    ModelError::InvalidResponse {
        reason: "Malformed retrieval response".into(),
    }
}

fn unavailable() -> ModelError {
    ModelError::Unavailable {
        reason: "Retrieval service unavailable".into(),
    }
}

// Neither provider reports a reliable token count for these calls.
fn usage(model: &str) -> Usage {
    Usage {
        model: model.into(),
        input_tokens: 0,
        output_tokens: 0,
    }
}

#[derive(Deserialize)]
struct Vectors {
    data: Vec<Vec<f32>>,
}

fn decode_vectors(
    bytes: &[u8],
    request: &EmbeddingRequest,
) -> Result<EmbeddingResponse, ModelError> {
    let vectors: Vectors = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let response = EmbeddingResponse {
        embeddings: vectors.data,
        usage: usage(&request.context.model),
    };
    check_embeddings(request, &response)?;
    for row in &response.embeddings {
        if !row.iter().all(|x| x.is_finite()) || !row.iter().any(|&x| x != 0.0) {
            return Err(invalid());
        }
    }
    Ok(response)
}

#[derive(Deserialize)]
struct Scores {
    #[serde(alias = "response")]
    results: Vec<Score>,
}

#[derive(Deserialize)]
struct Score {
    #[serde(alias = "id")]
    index: usize,
    #[serde(alias = "score")]
    relevance_score: f32,
}

pub(crate) fn decode_scores(
    bytes: &[u8],
    count: usize,
    model: &str,
) -> Result<Rankings, ModelError> {
    let reply: Scores = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if reply.results.len() != count {
        return Err(invalid());
    }
    let mut scores = vec![f32::NAN; count];
    for row in reply.results {
        let slot = scores.get_mut(row.index).ok_or_else(invalid)?;
        if !slot.is_nan() || !row.relevance_score.is_finite() {
            return Err(invalid());
        }
        *slot = row.relevance_score;
    }
    Ok(Rankings {
        scores,
        usage: usage(model),
    })
}

impl BgeCohere {
    /// # Errors
    /// Returns an error for invalid header characters or unavailable TLS.
    pub fn new(key: Option<&str>) -> Result<Self, ModelError> {
        crate::openai::install_crypto_provider()?;
        let key = key
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| {
                let mut header = HeaderValue::from_str(&format!("Bearer {v}"))
                    .map_err(|_| ModelError::Unauthorized)?;
                header.set_sensitive(true);
                Ok::<_, ModelError>(header)
            })
            .transpose()?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(DEADLINE)
            .build()
            .map_err(|_| unavailable())?;
        Ok(Self { client, key })
    }

    async fn vectors(request: &EmbeddingRequest) -> Result<EmbeddingResponse, ModelError> {
        if !matches!(request.context.model.as_str(), BGE_M3 | BGE_LARGE) {
            return Err(ModelError::UnknownModel {
                model: request.context.model.clone(),
            });
        }
        if request.inputs.is_empty() || request.inputs.len() > 16 || request.dimensions != 1024 {
            return Err(invalid());
        }
        let data = Self::cloudflare(&request.context.model, json!({"text":request.inputs})).await?;
        decode_vectors(&data, request)
    }

    async fn cloudflare(model: &str, payload: serde_json::Value) -> Result<Vec<u8>, ModelError> {
        let dir = tempfile::tempdir().map_err(|_| unavailable())?;
        let body = serde_json::to_vec(&payload).map_err(|_| invalid())?;
        tokio::fs::write(dir.path().join("request.json"), body)
            .await
            .map_err(|_| unavailable())?;
        #[cfg(windows)]
        let mut command = {
            // npm's Windows shim is cf.ps1. Never interpolate input into the shell.
            let mut c = Command::new("powershell.exe");
            c.creation_flags(0x0800_0000).args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                concat!(
                    "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; ",
                    "cf ai run $env:PG_CF_MODEL --body '@request.json'; exit $LASTEXITCODE"
                ),
            ]);
            c
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut c = Command::new("cf");
            c.args(["ai", "run", model, "--body", "@request.json"]);
            c
        };
        command.env_clear();
        command.env("PG_CF_MODEL", model);
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "ComSpec",
            "HOME",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "TEMP",
            "TMP",
            "XDG_CONFIG_HOME",
            "CLOUDFLARE_ACCOUNT_ID",
            "CLOUDFLARE_API_TOKEN",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let mut child = command
            .current_dir(dir.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| unavailable())?;
        let mut bytes = Vec::new();
        child
            .stdout
            .take()
            .ok_or_else(unavailable)?
            .take(MAX_RESPONSE as u64 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| unavailable())?;
        if bytes.len() > MAX_RESPONSE {
            return Err(invalid());
        }
        if !child.wait().await.map_err(|_| unavailable())?.success() {
            return Err(unavailable());
        }
        Ok(bytes)
    }
}

/// Route each operation to its metered client, independently of the workspace pair.
pub struct HostedRetrieval {
    pub nvidia: std::sync::Arc<dyn Embedder>,
    pub bge_cohere: std::sync::Arc<dyn Embedder>,
}

impl HostedRetrieval {
    fn client(&self, model: &str) -> &dyn Embedder {
        match model {
            BGE_M3 | BGE_LARGE | BGE_RERANK | COHERE_RERANK => self.bge_cohere.as_ref(),
            _ => self.nvidia.as_ref(),
        }
    }
}

impl Embedder for HostedRetrieval {
    fn embed<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        self.client(&request.context.model).embed(request)
    }

    fn embed_query<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        self.client(&request.context.model).embed_query(request)
    }

    fn rerank<'a>(
        &'a self,
        context: &'a CallContext,
        query: &'a str,
        passages: &'a [&'a str],
    ) -> BoxFuture<'a, Result<Rankings, ModelError>> {
        self.client(&context.model).rerank(context, query, passages)
    }
}

impl Embedder for BgeCohere {
    fn embed<'a>(
        &'a self,
        request: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        Box::pin(async move {
            timeout(DEADLINE, Self::vectors(request))
                .await
                .map_err(|_| ModelError::Timeout)?
        })
    }

    fn rerank<'a>(
        &'a self,
        context: &'a CallContext,
        query: &'a str,
        passages: &'a [&'a str],
    ) -> BoxFuture<'a, Result<Rankings, ModelError>> {
        Box::pin(async move {
            if context.model == BGE_RERANK {
                let contexts: Vec<_> = passages.iter().map(|text| json!({"text":text})).collect();
                let data = Self::cloudflare(
                    BGE_RERANK,
                    json!({"query":query,"contexts":contexts,"top_k":passages.len()}),
                )
                .await?;
                return decode_scores(&data, passages.len(), BGE_RERANK);
            }
            if context.model != COHERE_RERANK {
                return Err(ModelError::UnknownModel {
                    model: context.model.clone(),
                });
            }
            let key = self.key.as_ref().ok_or(ModelError::MissingApiKey)?;
            let body = json!({
                "model": COHERE_RERANK,
                "query": query,
                "documents": passages,
                "top_n": passages.len()
            });
            let mut response = self
                .client
                .post("https://api.cohere.com/v2/rerank")
                .header(AUTHORIZATION, key.clone())
                .json(&body)
                .send()
                .await
                .map_err(|e| {
                    if e.is_timeout() {
                        ModelError::Timeout
                    } else {
                        unavailable()
                    }
                })?;
            match response.status().as_u16() {
                200 => (),
                401 | 403 => return Err(ModelError::Unauthorized),
                429 => {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse().ok())
                        .map(Duration::from_secs);
                    tracing::warn!(?retry_after, "Cohere rate limit reached");
                    return Err(ModelError::RateLimited { retry_after });
                }
                status => {
                    tracing::warn!(status, "Cohere rejected ranking request");
                    return Err(unavailable());
                }
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| unavailable())? {
                if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE {
                    return Err(invalid());
                }
                bytes.extend_from_slice(&chunk);
            }
            decode_scores(&bytes, passages.len(), COHERE_RERANK)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::enums::UsageOperation;

    #[test]
    fn rank_scores_follow_input_order_and_reject_bad_indices() -> Result<(), ModelError> {
        let rows = |i| {
            json!({"results":[{"index":1,"relevance_score":0.8},{"index":i,"relevance_score":0.1}]})
                .to_string()
        };
        assert_eq!(
            decode_scores(rows(0).as_bytes(), 2, COHERE_RERANK)?.scores,
            [0.1, 0.8]
        );
        assert!(decode_scores(rows(1).as_bytes(), 2, COHERE_RERANK).is_err());
        assert!(decode_scores(rows(2).as_bytes(), 2, COHERE_RERANK).is_err());
        assert!(decode_scores(rows(0).as_bytes(), 3, COHERE_RERANK).is_err());
        assert_eq!(
            decode_scores(br#"{"response":[{"id":0,"score":0.8}]}"#, 1, BGE_RERANK)?.scores,
            [0.8]
        );
        Ok(())
    }

    #[test]
    fn embedding_shape_and_norm_are_checked() {
        let req = EmbeddingRequest {
            context: CallContext {
                topic_id: None,
                operation: UsageOperation::Embed,
                model: BGE_M3.into(),
            },
            inputs: vec!["paper".into()],
            dimensions: 1024,
        };
        for (width, value, valid) in [(1024, 0.5, true), (512, 0.5, false), (1024, 0.0, false)] {
            let reply = json!({"data":[vec![value;width]]}).to_string();
            assert_eq!(decode_vectors(reply.as_bytes(), &req).is_ok(), valid);
        }
        assert!(decode_vectors(br#"{"data":[]}"#, &req).is_err());
    }
}
