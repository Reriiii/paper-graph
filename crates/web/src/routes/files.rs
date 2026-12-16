//! Serves the original PDFs for stored papers.

use std::{fmt::Write, time::Duration};

use axum::{
    Router,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
    routing::get,
};
use domain::{
    dto::{IMAGE_REGION_SECTION, image_region_order},
    enums::PaperStatus,
    ids::{PaperId, PassageId},
};
use extract::{
    pdf::Limits,
    subprocess::{image_region_isolated, preview_isolated},
};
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
            .route("/region/{paper}/{passage}", get(serve_citation_image))
            .route("/{file}", get(serve_pdf))
            .fallback(|| async { PDF_NOT_FOUND }),
    )
}

async fn serve_citation_image(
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
    if saved.paper_id != paper
        || saved.page_start != saved.page_end
        || saved.section.as_deref() != Some(IMAGE_REGION_SECTION)
    {
        return Err(PDF_NOT_FOUND);
    }
    let order = image_region_order(&saved.text).ok_or(PDF_NOT_FOUND)?;
    let page = u32::try_from(saved.page_start).map_err(|_| PDF_NOT_FOUND)?;
    let path = FileStore::new(state.db.clone(), state.data_dir.join("files"))
        .path_for(paper)
        .await
        .map_err(pdf_store_error)?
        .ok_or(PDF_NOT_FOUND)?;
    let uri = image_region_isolated(
        &std::env::current_exe().map_err(|_| PDF_UNAVAILABLE)?,
        &path,
        page,
        order,
        &Limits::from_settings(&state.settings.ingest),
    )
    .await
    .map_err(|_| PDF_UNAVAILABLE)?
    .ok_or(PDF_NOT_FOUND)?;
    // The worker's data URL has already passed the fixed media type and ASCII alphabet checks.
    let mut response = Html(format!(
        "<!doctype html><html lang=\"en\"><title>Original image on PDF page {page}</title>+         <style>body{{margin:0;text-align:center;background:#202124}}img{{max-width:100%;height:auto}}</style>+         <img src=\"{uri}\" alt=\"Cited image from PDF page {page}\"></html>"
    )).into_response();
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; img-src data:; style-src 'unsafe-inline'; frame-ancestors 'self'",
        ),
    );
    Ok(response)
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
    let excerpt = if saved.section.as_deref() == Some(domain::dto::BOXED_URL_SECTION) {
        saved
            .text
            .split_once('\n')
            .and_then(|(_, text)| domain::dto::pdf_url_label(text))
            .unwrap_or(&saved.text)
    } else {
        &saved.text
    };
    match preview_isolated(&path, page, excerpt, &limits, timeout).await {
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
