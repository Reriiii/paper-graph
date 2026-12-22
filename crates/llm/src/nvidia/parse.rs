//! Optional help locating table cells. Output is never a verified citation.
use super::{Nvidia, invalid, transport};
use crate::{timing::Timer, traits::ModelError};
use reqwest::multipart::{Form, Part};
use std::time::Duration;

const PARSE: &str = "https://ai.api.nvidia.com/v1/retrieval/nvidia/nemotron-3.5-parse/parse";

impl Nvidia {
    /// Read one explicitly authorized benchmark image. The caller must verify
    /// any observation independently against the original pixels.
    ///
    /// # Errors
    /// Rejects non-PNG, oversized, truncated or unavailable responses.
    pub async fn parse_png(&self, png: Vec<u8>) -> Result<String, ModelError> {
        let mut timer = Timer::start("parse_page");
        let result = self.parse_page(png, &mut timer).await;
        timer.finish(if result.is_ok() { "ok" } else { "error" });
        result
    }

    async fn parse_page(&self, png: Vec<u8>, timer: &mut Timer) -> Result<String, ModelError> {
        if png.len() > 4 * 1024 * 1024 || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(invalid());
        }
        let key = self.key.as_ref().ok_or(ModelError::MissingApiKey)?;
        let part = Part::bytes(png)
            .file_name("page.png")
            .mime_str("image/png")
            .map_err(transport)?;
        let form = Form::new().part("document", part);
        let mut response = self
            .client
            .post(PARSE)
            .timeout(Duration::from_secs(20))
            .header(reqwest::header::AUTHORIZATION, key.clone())
            .multipart(form)
            .send()
            .await
            .map_err(transport)?;
        timer.headers(response.status().as_u16());
        match response.status().as_u16() {
            200 => {}
            401 | 403 => return Err(ModelError::Unauthorized),
            429 => return Err(ModelError::RateLimited { retry_after: None }),
            _ => return Err(super::unavailable()),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if bytes.len().saturating_add(chunk.len()) > 128 * 1024 {
                return Err(invalid());
            }
            bytes.extend_from_slice(&chunk);
        }
        decode(&bytes, timer)
    }
}

fn decode(bytes: &[u8], timer: &mut Timer) -> Result<String, ModelError> {
    #[derive(serde::Deserialize)]
    struct Output {
        content: String,
        finish_reason: String,
        usage: Usage,
    }
    #[derive(serde::Deserialize)]
    struct Usage {
        output_tokens: u32,
    }
    let result: Output = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    timer.usage(0, result.usage.output_tokens);
    if result.finish_reason != "stop"
        || result.content.trim().is_empty()
        || result.content.len() > 32 * 1024
    {
        return Err(invalid());
    }
    Ok(result.content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rejects_truncation_and_incomplete_payloads() {
        let check = |text: &str, reason: &str| {
            decode(
                serde_json::json!({"content":text,"finish_reason":reason,
            "usage":{"output_tokens":21}})
                .to_string()
                .as_bytes(),
                &mut Timer::start("test"),
            )
        };
        assert!(check("label", "stop").is_ok());
        assert!(check("label", "length").is_err());
        assert!(check(" ", "stop").is_err());
        assert!(check(&"x".repeat(32769), "stop").is_err());
    }
}
