//! Serves the original PDFs for stored papers.

use std::{fmt::Write, time::Duration};

use axum::{
    Router,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
use domain::{
    enums::PaperStatus,
    ids::{PaperId, PassageId},
};
use extract::{pdf::Limits, subprocess::preview_isolated};
use store::{
    db::StoreError,
    files::{FileStore, sanitize_display_name},
    passages::PassageRepo,
};
use tokio::sync::Semaphore;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::server::AppState;

type FileError = (StatusCode, &'static str);
const PDF_NOT_FOUND: FileError = (StatusCode::NOT_FOUND, "PDF not found");
const PDF_UNAVAILABLE: FileError = (StatusCode::INTERNAL_SERVER_ERROR, "Could not read PDF");
static PDF_PREVIEWS: Semaphore = Semaphore::const_new(2);

/// Routes for inline PDF responses.
pub fn router() -> Router<AppState> {
    Router::new().nest(
        "/files/",
        Router::new()
            .route("/preview/{paper}/{passage}", get(serve_citation_pdf))
            .route("/{file}", get(serve_pdf))
            .fallback(|| async { PDF_NOT_FOUND }),
    )
}

async fn serve_citation_pdf(
    State(state): State<AppState>,
    Path((paper, passage)): Path<(PaperId, PassageId)>,
) -> Result<Response, FileError> {
    let saved = PassageRepo::new(state.db.clone())
        .get(passage)
        .await
        .map_err(|error| match error {
            StoreError::NotFound { .. } => PDF_NOT_FOUND,
            other => pdf_store_error(other),
        })?;
    if saved.paper_id != paper {
        return Err(PDF_NOT_FOUND);
    }
    let fallback = || {
        Redirect::to(&format!(
            "/papers/{paper}?passage={passage}&view=passage&pdf=unavailable"
        ))
        .into_response()
    };
    let Some(path) = FileStore::new(state.db.clone(), state.data_dir.join("files"))
        .path_for(paper)
        .await
        .map_err(pdf_store_error)?
    else {
        return Ok(fallback());
    };
    let Ok(page) = usize::try_from(saved.page_start) else {
        return Ok(fallback());
    };
    let Ok(_permit) = PDF_PREVIEWS.try_acquire() else {
        return Ok(fallback());
    };
    let limits = Limits::from_settings(&state.settings.ingest);
    let timeout = Duration::from_secs(
        state
            .settings
            .ingest
            .extract_timeout_secs
            .unsigned_abs()
            .min(10),
    );
    match preview_isolated(&path, page, &saved.text, &limits, timeout).await {
        Ok(Some(bytes)) => {
            let mut response = bytes.into_response();
            inline_pdf_headers(
                response.headers_mut(),
                "Citation preview.pdf",
                "private, no-store",
            );
            Ok(response)
        }
        Ok(None) | Err(_) => Ok(fallback()),
    }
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

    inline_pdf_headers(response.headers_mut(), &original_name, "private, max-age=0");
    Ok(response.into_response())
}

fn inline_pdf_headers(headers: &mut axum::http::HeaderMap, filename: &str, cache: &'static str) {
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(header::CONTENT_DISPOSITION, inline_disposition(filename));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    // CSP sandbox can interfere with native PDF viewers. Permit the same-origin PDF embed
    // while denying scripts and other resource types.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; object-src 'self'"),
    );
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
