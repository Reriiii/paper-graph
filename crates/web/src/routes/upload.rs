//! Multipart PDF ingestion. Page limits are checked later by the isolated extractor.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        DefaultBodyLimit, Multipart, Path, State,
        multipart::{Field, MultipartError},
    },
    http::StatusCode,
    routing::post,
};
use domain::{
    dto::UploadResult,
    enums::{JobStage, MetadataSource, PaperStatus},
    ids::{PaperId, TopicId},
};
use scholar::download::{PDF_HEADER_BYTES, has_pdf_magic};
use sha2::{Digest, Sha256};
use store::{
    db::StoreError,
    files::{FileStore, FileStoreError, sanitize_display_name},
    jobs::JobRepo,
    papers::{MetadataUpdate, NewPaper, PaperRepo},
    topics::TopicRepo,
};
use tempfile::{NamedTempFile, TempPath};
use tokio::{fs::File, io::AsyncWriteExt};

use crate::server::AppState;

type RequestError = (StatusCode, &'static str);
const BAD_FIELDS: RequestError = (StatusCode::BAD_REQUEST, "Missing or invalid upload fields.");
const SAVE_ERROR: &str = "Could not save this PDF. Please try again.";
const NOT_PDF: &str = "This file isn't a PDF.";

/// Allow twenty default 50 MB files plus 1 MB of form overhead on these routes only.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/upload", post(upload))
        .route("/api/papers/{id}/pdf", post(attach_pdf))
        .layer(DefaultBodyLimit::max(1_001_000_000))
}

fn max_bytes(state: &AppState) -> u64 {
    extract::pdf::Limits::from_settings(&state.settings.ingest).max_file_bytes
}

fn malformed(error: MultipartError) -> RequestError {
    (error.status(), "Could not read the multipart upload.")
}

fn lookup_error(error: StoreError) -> RequestError {
    match error {
        StoreError::NotFound { .. } => (StatusCode::NOT_FOUND, "Topic or paper not found."),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, SAVE_ERROR),
    }
}

// Bound the scalar field separately from the much larger multipart body.
async fn read_id(mut field: Field<'_>) -> Result<i64, RequestError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(malformed)? {
        if bytes.len().saturating_add(chunk.len()) > 20 {
            return Err(BAD_FIELDS);
        }
        bytes.extend_from_slice(&chunk);
    }
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|s| s.parse().ok())
        .ok_or(BAD_FIELDS)
}

async fn upload(
    State(state): State<AppState>,
    mut form: Multipart,
) -> Result<Json<Vec<UploadResult>>, RequestError> {
    let mut topic = None;
    let mut files = Vec::new();
    // Validate the whole form before committing anything, even when topic_id comes last.
    while let Some(field) = form.next_field().await.map_err(malformed)? {
        match field.name() {
            Some("topic_id") if topic.is_none() => {
                let id = TopicId::new(read_id(field).await?);
                TopicRepo::new(state.db.clone())
                    .get(id)
                    .await
                    .map_err(lookup_error)?;
                topic = Some(id);
            }
            // Bound per-part bookkeeping even for a body full of empty files.
            Some("file") if files.len() < 1024 => files.push(read_file(&state, field).await?),
            _ => return Err(BAD_FIELDS),
        }
    }
    let topic = topic.filter(|_| !files.is_empty()).ok_or(BAD_FIELDS)?;
    let mut results = Vec::with_capacity(files.len());
    for file in files {
        results.push(finish(&state, Target::Topic(topic), file).await);
    }
    Ok(Json(results))
}

async fn attach_pdf(
    State(state): State<AppState>,
    Path(id): Path<PaperId>,
    mut form: Multipart,
) -> Result<Json<UploadResult>, RequestError> {
    let paper = PaperRepo::new(state.db.clone())
        .get(id)
        .await
        .map_err(lookup_error)?;
    if paper.status != PaperStatus::MetadataOnly {
        return Err((
            StatusCode::CONFLICT,
            "Only metadata-only papers can have a PDF attached.",
        ));
    }
    let mut file = None;
    let mut saw_id = false;
    while let Some(field) = form.next_field().await.map_err(malformed)? {
        match field.name() {
            Some("file") if file.is_none() => file = Some(read_file(&state, field).await?),
            Some("paper_id") if !saw_id => {
                if read_id(field).await? != id.get() {
                    return Err(BAD_FIELDS);
                }
                saw_id = true;
            }
            _ => return Err(BAD_FIELDS),
        }
    }
    Ok(Json(
        finish(&state, Target::Paper(id), file.ok_or(BAD_FIELDS)?).await,
    ))
}

struct Staged {
    path: TempPath,
    name: String,
    hash: String,
    size: u64,
}

#[derive(Debug, thiserror::Error)]
enum StageError {
    #[error(transparent)]
    Multipart(#[from] MultipartError),
    #[error("{SAVE_ERROR}")]
    Io(#[from] std::io::Error),
    #[error("This file is larger than {0} MB.")]
    Oversize(u64),
    #[error("{NOT_PDF}")]
    NotPdf,
}

async fn read_file(
    state: &AppState,
    mut field: Field<'_>,
) -> Result<Result<Staged, String>, RequestError> {
    match stage(state, &mut field).await {
        Ok(file) => Ok(Ok(file)),
        Err(StageError::Multipart(error)) => Err(malformed(error)),
        Err(error) => {
            // The temp file has already been dropped. Discard only this part.
            while field.chunk().await.map_err(malformed)?.is_some() {}
            Ok(Err(error.to_string()))
        }
    }
}

async fn stage(state: &AppState, field: &mut Field<'_>) -> Result<Staged, StageError> {
    let dir = state.data_dir.join("tmp");
    let temp = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&dir)?;
        NamedTempFile::new_in(dir)
    })
    .await
    .map_err(std::io::Error::other)??;
    let (handle, path) = temp.into_parts();
    let mut output = File::from_std(handle);
    let mut hash = Sha256::new();
    let mut size = 0_u64;
    let mut header = Vec::with_capacity(PDF_HEADER_BYTES);
    let limit = max_bytes(state);
    while let Some(chunk) = field.chunk().await? {
        size = size.saturating_add(chunk.len() as u64);
        if size > limit {
            return Err(StageError::Oversize(limit / 1_000_000));
        }
        if header.len() < PDF_HEADER_BYTES {
            header.extend(chunk.iter().take(PDF_HEADER_BYTES - header.len()));
            if header.len() == PDF_HEADER_BYTES && !has_pdf_magic(&header) {
                return Err(StageError::NotPdf);
            }
        }
        hash.update(&chunk);
        output.write_all(&chunk).await?;
    }
    if !has_pdf_magic(&header) {
        return Err(StageError::NotPdf);
    }
    output.flush().await?;
    Ok(Staged {
        path,
        name: sanitize_display_name(field.file_name().unwrap_or_default()),
        hash: format!("{:x}", Bytes::copy_from_slice(&hash.finalize())),
        size,
    })
}

#[derive(Clone, Copy)]
enum Target {
    Topic(TopicId),
    Paper(PaperId),
}

async fn finish(state: &AppState, target: Target, file: Result<Staged, String>) -> UploadResult {
    let file = match file {
        Ok(file) => file,
        Err(reason) => return UploadResult::Rejected { reason },
    };
    match save(state, target, file).await {
        Ok(result) => result,
        Err(_) => {
            tracing::error!("Could not persist upload");
            UploadResult::Rejected {
                reason: SAVE_ERROR.into(),
            }
        }
    }
}

async fn save(
    state: &AppState,
    target: Target,
    file: Staged,
) -> Result<UploadResult, FileStoreError> {
    let papers = PaperRepo::new(state.db.clone());
    let topics = TopicRepo::new(state.db.clone());
    let files = FileStore::new(state.db.clone(), state.data_dir.join("files"))
        .with_max_file_bytes(max_bytes(state));
    if let Some(existing) = papers
        .find_duplicate(None, None, None, Some(&file.hash))
        .await?
    {
        return Ok(UploadResult::Duplicate { existing });
    }
    let id = match target {
        Target::Topic(_) => {
            let title = file
                .name
                .rsplit_once('.')
                .filter(|(_, ext)| ext.eq_ignore_ascii_case("pdf"))
                .map_or(file.name.as_str(), |(stem, _)| stem);
            let mut paper = NewPaper::new(title, PaperStatus::Processing, MetadataSource::Pdf);
            paper.content_hash = Some(file.hash.clone());
            match papers.insert(paper).await {
                Ok(id) => id,
                Err(error @ StoreError::Conflict { .. }) => {
                    // Another upload or import can save the same hash after our lookup.
                    let existing = papers
                        .find_duplicate(None, None, None, Some(&file.hash))
                        .await?
                        .ok_or(error)?;
                    return Ok(UploadResult::Duplicate { existing });
                }
                Err(error) => return Err(error.into()),
            }
        }
        Target::Paper(id) => id,
    };
    if let Err(error) = files
        .store_file(id, &file.path, &file.hash, &file.name, file.size)
        .await
    {
        if matches!(target, Target::Topic(_)) {
            papers.delete(id).await?;
        }
        return Err(error);
    }
    match target {
        Target::Topic(topic) => {
            if let Err(error) = topics.add_paper(topic, id).await {
                files.delete_for_paper(id).await?;
                papers.delete(id).await?;
                return Err(error.into());
            }
        }
        Target::Paper(_) => {
            let update = MetadataUpdate {
                content_hash: Some(file.hash),
                ..Default::default()
            };
            if let Err(error) = papers.apply_metadata(id, update, MetadataSource::Pdf).await {
                files.delete_for_paper(id).await?;
                return Err(error.into());
            }
            papers.set_status(id, PaperStatus::Processing, None).await?;
        }
    }
    if let Err(error) = JobRepo::new(state.db.clone())
        .enqueue(id, JobStage::Extract)
        .await
    {
        papers
            .set_status(
                id,
                PaperStatus::Failed,
                Some("Could not queue extraction. Please retry.".into()),
            )
            .await?;
        return Err(error.into());
    }
    state.jobs_wake.notify_one();
    ingest::connect::refresh_paper(&state.db, id, state.graph_limit().await.unwrap_or(5)).await?;
    Ok(UploadResult::Accepted { paper_id: id })
}
