//! Serves the original PDFs for stored papers.

use std::fmt::Write;

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use domain::{enums::PaperStatus, ids::PaperId};
use store::{
    db::StoreError,
    files::{FileStore, sanitize_display_name},
};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::server::AppState;

type FileError = (StatusCode, &'static str);
const PDF_NOT_FOUND: FileError = (StatusCode::NOT_FOUND, "PDF not found");
const PDF_UNAVAILABLE: FileError = (StatusCode::INTERNAL_SERVER_ERROR, "Could not read PDF");

/// Routes for inline PDF responses.
pub fn router() -> Router<AppState> {
    Router::new().nest(
        "/files/",
        Router::new()
            .route("/{file}", get(serve_pdf))
            .fallback(|| async { PDF_NOT_FOUND }),
    )
}

fn paper_id(path: &str) -> Option<PaperId> {
    let digits = path.strip_prefix('/')?.strip_suffix(".pdf")?;
    // Require the canonical decimal ID with no sign or leading zero.
    if digits.starts_with('0') || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

async fn serve_pdf(State(state): State<AppState>, request: Request) -> Result<Response, FileError> {
    // Validate the raw suffix before any percent decoding.
    let paper_id = paper_id(request.uri().path()).ok_or(PDF_NOT_FOUND)?;
    let files = FileStore::new(state.db.clone(), state.data_dir.join("files"));
    let path = files
        .path_for(paper_id)
        .await
        .map_err(|error| match error {
            StoreError::Corrupt { .. } => PDF_NOT_FOUND,
            other => pdf_store_error(other),
        })?
        .ok_or(PDF_NOT_FOUND)?;
    let stored_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(PDF_NOT_FOUND)?
        .to_owned();
    // Use the validated name to keep the header tied to the resolved file if its row changes.
    let original_name: String = state
        .db
        .call(move |db| {
            let mut statement = db.prepare(
                "SELECT original_name FROM paper_file JOIN paper ON paper.id = paper_id
                 WHERE paper_id = ?1 AND stored_name = ?2 AND paper.status <> ?3",
            )?;
            let mut rows = statement.query((
                paper_id.get(),
                stored_name,
                PaperStatus::MetadataOnly.as_str(),
            ))?;
            Ok(rows.next()?.map(|row| row.get(0)).transpose()?)
        })
        .await
        .map_err(pdf_store_error)?
        .ok_or(PDF_NOT_FOUND)?;

    let Ok(mut response) = ServeFile::new(path).oneshot(request).await;
    match response.status() {
        StatusCode::NOT_FOUND => return Err(PDF_NOT_FOUND),
        StatusCode::INTERNAL_SERVER_ERROR => return Err(PDF_UNAVAILABLE),
        StatusCode::OK | StatusCode::PARTIAL_CONTENT | StatusCode::NOT_MODIFIED => {}
        _ => return Ok(response.into_response()),
    }

    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        inline_disposition(&original_name),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=0"),
    );
    // CSP sandbox can interfere with native PDF viewers. Permit the same-origin PDF embed
    // while denying scripts and other resource types.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; object-src 'self'"),
    );
    Ok(response.into_response())
}

fn pdf_store_error(error: StoreError) -> FileError {
    tracing::error!(%error, "Could not read PDF metadata");
    PDF_UNAVAILABLE
}

fn inline_disposition(original_name: &str) -> HeaderValue {
    let name = sanitize_display_name(original_name);
    let ascii: String = name
        .chars()
        .filter(|ch| ch.is_ascii() && !matches!(ch, '"' | '\\'))
        .collect();
    let fallback = if ascii.trim().is_empty() || ascii == ".pdf" {
        "document.pdf"
    } else {
        &ascii
    };
    let mut value = format!("inline; filename=\"{fallback}\"; filename*=UTF-8''");
    for byte in name.bytes() {
        // RFC 5987 permits only attr-char bytes without percent encoding.
        if byte.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&byte) {
            value.push(char::from(byte));
        } else {
            // Writing to a String is infallible.
            let _ = write!(value, "%{byte:02X}");
        }
    }
    HeaderValue::from_str(&value).unwrap_or(HeaderValue::from_static(
        "inline; filename=\"document.pdf\"; filename*=UTF-8''document.pdf",
    ))
}
