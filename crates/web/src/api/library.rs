//! Leptos server functions for topics, paper management, and the paper viewer.

use domain::{
    dto::{ImportResult, PaperDetail, PaperStatusEvent, PaperSummary, PaperText, TopicSummary},
    enums::PaperStatus,
    error::AppError,
    ids::{PaperId, PassageId, TopicId},
};
use leptos::{
    prelude::server,
    server_fn::{
        BoxedStream, Websocket,
        codec::{Json, JsonEncoding},
        error::{FromServerFnError, ServerFnErrorErr},
    },
};
use serde::{Deserialize, Serialize};

#[cfg(feature = "ssr")]
use {
    crate::server::AppState,
    domain::{
        dto::{CharRange, PageText},
        enums::{JobStage, JobStatus, MetadataSource},
        values::{PublicationYear, TopicDescription, TopicName},
    },
    extract::pdf::{ExtractedDocument, Limits},
    futures::{StreamExt, TryStreamExt, stream},
    ingest::{
        import::{ImportError, ImportOutcome},
        pipeline::remove_extracted,
    },
    leptos::context::use_context,
    std::{
        fs::File,
        io::{self, Read},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    },
    store::{
        authors::{AuthorRepo, normalize_name},
        db::StoreError,
        files::FileStore,
        jobs::{Job, JobRepo},
        papers::{MetadataUpdate, PaperRepo},
        passages::PassageRepo,
        references::ReferenceRepo,
        timestamp,
        topics::TopicRepo,
    },
    time::OffsetDateTime,
    tokio::{sync::broadcast, task::spawn_blocking},
};

/// Optional criteria for the papers visible in a topic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperFilter {
    /// Match the current ingestion status.
    pub status: Option<PaperStatus>,
    /// Match a normalized author-name prefix.
    pub author: Option<String>,
    /// Match known publication years in this inclusive range.
    pub year_range: Option<(i32, i32)>,
    /// Match a case-insensitive substring in the title or abstract.
    pub text: Option<String>,
}

// Keep Leptos's required transport trait in web and AppError in domain. Transparent
// encoding also lets HTTP callers deserialize the error body as AppError directly.
#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct WireError(pub(crate) AppError);

impl FromServerFnError for WireError {
    type Encoder = JsonEncoding;

    fn from_server_fn_error(error: ServerFnErrorErr) -> Self {
        if matches!(
            error,
            ServerFnErrorErr::Args(_)
                | ServerFnErrorErr::MissingArg(_)
                | ServerFnErrorErr::Deserialization(_)
        ) {
            return Self(AppError::validation(
                "request",
                "The request arguments are invalid.",
            ));
        }
        #[cfg(feature = "ssr")]
        return Self(internal("Library server function transport", error));
        #[cfg(not(feature = "ssr"))]
        Self(AppError::Internal {
            incident_id: "library-transport".into(),
        })
    }
}

macro_rules! json_server {
    (
        $(#[$doc:meta])*
        fn $name:ident($($arg:ident: $ty:ty),* $(,)?) -> $out:ty;
        $endpoint:literal $body:block
    ) => {
        $(#[$doc])*
        pub async fn $name($($arg: $ty),*) -> Result<$out, AppError> {
            $name::call($($arg),*).await.map_err(|error| error.0)
        }

        mod $name {
            use super::*;

            #[server(input = Json, output = Json, endpoint = $endpoint)]
            pub(super) async fn call($($arg: $ty),*) -> Result<$out, WireError> {
                let result: Result<$out, AppError> = async move $body.await;
                result.map_err(WireError)
            }
        }
    };
}

pub(crate) use json_server;
json_server! {
    /// Returns the topics in the workspace.
    fn list_topics() -> Vec<TopicSummary>;
    "list_topics" {
        Ok(TopicRepo::new(state()?.db).list().await?)
    }
}

json_server! {
    /// Creates a topic with a unique name.
    fn create_topic(name: String, description: Option<String>) -> TopicId;
    "create_topic" {
        let name = topic_name(&name)?;
        let description = description.as_deref().map(TopicDescription::new).transpose()?;
        let app=state()?;
        let threshold=app.current_settings().await?.graph.default_similarity_threshold;
        let topics=TopicRepo::new(app.db);
        let id=topics.create(name, description).await.map_err(topic_error)?;
        topics.set_similarity_threshold(id,threshold).await?;
        Ok(id)
    }
}

json_server! {
    /// Changes the supplied topic fields in one update.
    fn update_topic(
        id: TopicId,
        name: Option<String>,
        description: Option<String>,
        similarity_threshold: Option<f64>,
    ) -> ();
    "update_topic" {
        let name = name.as_deref().map(topic_name).transpose()?;
        let description = description.as_deref().map(TopicDescription::new).transpose()?;
        if similarity_threshold.is_some_and(|value| !(0.0..=1.0).contains(&value)) {
            return Err(AppError::validation(
                "similarity_threshold",
                "Enter a similarity threshold between 0 and 1.",
            ));
        }

        let state = state()?;
        if name.is_none() && description.is_none() && similarity_threshold.is_none() {
            TopicRepo::new(state.db).get(id).await?;
            return Ok(());
        }

        // Apply the patch together so a rejected rename doesn't save other fields.
        state.db.call(move |db| {
            let updated_at = timestamp::encode(OffsetDateTime::now_utc())?;
            let changed = db.execute(
                "UPDATE topic
                 SET name = coalesce(?1, name), name_key = coalesce(?2, name_key),
                     description = coalesce(?3, description),
                     similarity_threshold = coalesce(?4, similarity_threshold), updated_at = ?5
                 WHERE id = ?6",
                (
                    name.as_ref().map(TopicName::as_str),
                    name.as_ref().map(TopicName::normalized_key),
                    description.as_ref().map(TopicDescription::as_str),
                    similarity_threshold,
                    updated_at,
                    id.get(),
                ),
            )?;
            if changed == 0 {
                return Err(StoreError::NotFound { entity: "topic" });
            }
            Ok(())
        }).await.map_err(topic_error)?;
        if similarity_threshold.is_some(){
            graph::connections::rebuild(&state.db,id,state.graph_limit().await?).await?;
        }
        Ok(())
    }
}

json_server! {
    /// Deletes a topic and preserves its papers in the workspace.
    fn delete_topic(id: TopicId) -> ();
    "delete_topic" {
        Ok(TopicRepo::new(state()?.db).delete(id).await?)
    }
}

json_server! {
    /// Imports a DOI or arXiv identifier into a topic and queues any downloaded PDF.
    fn import_identifier(topic_id: TopicId, identifier: String) -> ImportResult;
    "import_identifier" {
        let state = state()?;
        TopicRepo::new(state.db.clone()).get(topic_id).await?;
        let result=match state.importer.import(&identifier, Some(topic_id)).await.map_err(import_error)? {
            ImportOutcome::Queued { paper } => {
                state.jobs_wake.notify_one();
                ImportResult::Accepted { paper_id: paper, status: PaperStatus::Processing }
            }
            ImportOutcome::MetadataOnly { paper, .. } => ImportResult::Accepted {
                paper_id: paper,
                status: PaperStatus::MetadataOnly,
            },
            ImportOutcome::Duplicate { existing } => return Ok(ImportResult::Duplicate { existing }),
        };
        graph::connections::rebuild(&state.db,topic_id,state.graph_limit().await?).await?;
        Ok(result)
    }
}

json_server! {
    /// Lists a topic's papers with their authors and ingestion state.
    fn list_papers(topic_id: TopicId, filter: PaperFilter) -> Vec<PaperSummary>;
    "list_papers" {
        let state = state()?;
        if filter.year_range.is_some_and(|(start, end)| start > end) {
            return Err(AppError::validation("year_range", "The start year must come before or equal the end year."));
        }
        TopicRepo::new(state.db.clone()).get(topic_id).await?;
        let text = filter.text.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(str::to_lowercase);
        let mut papers = PaperRepo::new(state.db.clone()).list_in_topic(topic_id).await?;
        papers.retain(|paper| {
            filter.status.is_none_or(|status| paper.status == status)
                && filter.year_range.is_none_or(|(start, end)| paper.year.is_some_and(|year| (start..=end).contains(&year)))
                && text.as_deref().is_none_or(|text| {
                    paper.title.to_lowercase().contains(text)
                        || paper.abstract_text.as_ref().is_some_and(|value| value.to_lowercase().contains(text))
                })
        });

        let authors = AuthorRepo::new(state.db.clone());
        if let Some(author) = filter.author.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
            let matching = authors.papers_by_author(author).await?;
            papers.retain(|paper| matching.binary_search(&paper.id).is_ok());
        }
        let ids: Vec<_> = papers.iter().map(|paper| paper.id).collect();
        let mut author_names = authors.authors_of_many(&ids).await?;
        let jobs = JobRepo::new(state.db);
        for paper in &mut papers {
            paper.authors = author_names.remove(&paper.id).unwrap_or_default();
            paper.stage = paper_stage(&jobs, paper.id, paper.status).await?;
        }
        Ok(papers)
    }
}

json_server! {
    /// Returns the paper's metadata, topic memberships, and references.
    fn get_paper(paper_id: PaperId) -> PaperDetail;
    "get_paper" {
        let state = state()?;
        let paper = PaperRepo::new(state.db.clone()).get(paper_id).await?;
        let authors = AuthorRepo::new(state.db.clone()).authors_of(paper_id).await?;
        let stage = paper_stage(&JobRepo::new(state.db.clone()), paper_id, paper.status).await?;
        let topics = TopicRepo::new(state.db.clone()).topics_of(paper_id).await?;
        let references = ReferenceRepo::new(state.db.clone()).list_for_paper(paper_id).await?;
        let pdf = FileStore::new(state.db, state.data_dir.join("files")).path_for(paper_id).await?;
        let has_pdf = match pdf {
            Some(path) => tokio::fs::try_exists(path).await.map_err(|error| internal("Check stored PDF", error))?,
            None => false,
        };

        Ok(PaperDetail {
            summary: PaperSummary {
                id: paper_id,
                title: paper.title,
                authors,
                year: paper.year.map(PublicationYear::get),
                abstract_text: paper.abstract_text,
                status: paper.status,
                stage,
                failure_reason: paper.failure_reason,
            },
            doi: paper.doi.map(|id| id.to_string()),
            arxiv_id: paper.arxiv_id.map(|id| id.to_string()),
            openalex_id: paper.openalex_id,
            has_pdf,
            page_count: paper.page_count,
            topics,
            references: references.into_iter().map(Into::into).collect(),
        })
    }
}

json_server! {
    /// Saves supplied bibliographic corrections and protects them from automatic updates.
    fn update_paper_metadata(
        paper_id: PaperId,
        title: Option<String>,
        authors: Option<Vec<String>>,
        year: Option<i32>,
        r#abstract: Option<String>,
    ) -> ();
    "update_paper_metadata" {
        if title.as_ref().is_some_and(|title| title.trim().is_empty() || title.contains('\0') || title.chars().count()>1024) {
            return Err(AppError::validation("title", "Enter a title of up to 1,024 characters."));
        }
        if let Some(names) = &authors {
            if names.len() > 500 {
                return Err(AppError::validation("authors", "Enter no more than 500 authors."));
            }
            if names.iter().any(|name| name.contains('\0') || normalize_name(name).is_empty()) {
                return Err(AppError::validation("authors", "Enter a name for each author."));
            }
        }
        let year = year.map(|year| PublicationYear::new(year, OffsetDateTime::now_utc().year())).transpose()?;
        let state = state()?;
        let update = MetadataUpdate { title, year, abstract_text: r#abstract, ..Default::default() };
        PaperRepo::new(state.db.clone()).apply_metadata(paper_id, update, MetadataSource::User).await?;

        if let Some(names) = authors {
            // The scalar metadata repo doesn't own author links. Mark these before
            // replacing the list so new automatic metadata updates skip the authors.
            state.db.call(move |db| {
                db.execute(
                    "UPDATE paper SET user_edited_fields = json_insert(user_edited_fields, '$[#]', 'authors'),
                                      updated_at = ?1
                     WHERE id = ?2 AND NOT EXISTS (
                         SELECT 1 FROM json_each(user_edited_fields) WHERE value = 'authors'
                     )",
                    (timestamp::encode(OffsetDateTime::now_utc())?, paper_id.get()),
                )?;
                Ok(())
            }).await?;
            AuthorRepo::new(state.db.clone()).set_paper_authors(paper_id, &names).await?;
        }
        ingest::connect::refresh_paper(&state.db,paper_id,state.graph_limit().await?).await?;
        Ok(())
    }
}

json_server! {
    /// Adds the existing paper to a topic.
    fn add_paper_to_topic(paper_id: PaperId, topic_id: TopicId) -> ();
    "add_paper_to_topic" {
        let app=state()?;
        TopicRepo::new(app.db.clone()).add_paper(topic_id, paper_id).await?;
        Ok(graph::connections::rebuild(&app.db,topic_id,app.graph_limit().await?).await?)
    }
}

json_server! {
    /// Removes the paper from one topic, keeping it in the workspace.
    fn remove_paper_from_topic(paper_id: PaperId, topic_id: TopicId) -> ();
    "remove_paper_from_topic" {
        let app=state()?;
        TopicRepo::new(app.db.clone()).remove_paper(topic_id, paper_id).await?;
        Ok(graph::connections::rebuild(&app.db,topic_id,app.graph_limit().await?).await?)
    }
}

json_server! {
    /// Deletes the paper, its stored PDF and text, and its cascading library records.
    fn delete_paper(paper_id: PaperId) -> ();
    "delete_paper" {
        let state = state()?;
        let papers = PaperRepo::new(state.db.clone());
        papers.get(paper_id).await?;
        let topics=TopicRepo::new(state.db.clone()).topics_of(paper_id).await?;
        FileStore::new(state.db.clone(), state.data_dir.join("files"))
            .delete_for_paper(paper_id)
            .await
            .map_err(|error| internal("Delete stored PDF", error))?;
        let dir = state.data_dir.join("extracted");
        spawn_blocking(move || remove_extracted(&dir, paper_id))
            .await
            .map_err(|error| internal("Join extraction deletion", error))?
            .map_err(|error| internal("Delete extracted text", error))?;
        papers.delete(paper_id).await?;
        let limit=state.graph_limit().await?;
        for topic in topics{
            graph::connections::rebuild(&state.db,topic.id,limit).await?;
        }
        Ok(())
    }
}

json_server! {
    /// Requeues work for a failed paper and wakes the ingestion runner.
    fn retry_paper(paper_id: PaperId) -> ();
    "retry_paper" {
        let state = state()?;
        // Complete the status and queue writes even if the request disconnects.
        tokio::spawn(requeue_failed_paper(state, paper_id))
            .await
            .map_err(|error| internal("Join paper retry", error))?
    }
}

json_server! {
    /// Queues full ingestion again for a ready paper.
    fn reprocess_paper(paper_id: PaperId) -> ();
    "reprocess_paper" {
        let state = state()?;
        if !JobRepo::new(state.db.clone()).reprocess_ready(paper_id).await? {
            PaperRepo::new(state.db).get(paper_id).await?;
            return Err(AppError::validation(
                "status",
                "A paper must be ready and have no active jobs before reprocessing.",
            ));
        }
        state.jobs_wake.notify_one();
        Ok(())
    }
}

json_server! {
    /// Loads extracted pages and the optional passage highlight in paper-wide coordinates.
    fn get_paper_text(paper_id: PaperId, around_passage: Option<PassageId>) -> PaperText;
    "get_paper_text" {
        let state = state()?;
        PaperRepo::new(state.db.clone()).get(paper_id).await?;
        let passage = if let Some(id) = around_passage {
            let passage = PassageRepo::new(state.db).get(id).await?;
            if passage.paper_id != paper_id {
                return Err(AppError::not_found("passage"));
            }
            Some(passage)
        } else {
            None
        };
        let limits = Limits::from_settings(&state.settings.ingest);
        let path = state.data_dir.join("extracted").join(format!("{paper_id}.json"));
        let Some((pages, char_count)) = spawn_blocking(move || read_pages(path, limits))
            .await
            .map_err(|error| internal("Join text read", error))??
        else {
            return Ok(PaperText { pages: Vec::new(), highlight: None });
        };
        let highlight = passage
            .filter(|passage| passage.section.as_deref() != Some(domain::dto::IMAGE_REGION_SECTION))
            .map(|passage| {
                let start = usize::try_from(passage.char_start).ok();
                let end = usize::try_from(passage.char_end).ok();
                match (start, end) {
                    (Some(start), Some(end)) if start < end && end <= char_count => Ok(CharRange { start, end }),
                    _ => Err(internal("Read passage highlight", "passage range is outside extracted text")),
                }
            }).transpose()?;
        Ok(PaperText { pages, highlight })
    }
}

/// Subscribes to live ingestion status changes for the given topic.
#[cfg(feature = "ssr")]
pub async fn paper_status_stream(
    topic_id: TopicId,
) -> Result<BoxedStream<PaperStatusEvent, AppError>, AppError> {
    Ok(topic_events(state()?, topic_id).await?.into())
}

/// Subscribes to live ingestion status changes for the given topic.
#[cfg(not(feature = "ssr"))]
pub async fn paper_status_stream(
    topic_id: TopicId,
) -> Result<BoxedStream<PaperStatusEvent, AppError>, AppError> {
    use futures::{TryStreamExt, stream};

    let input = stream::once(std::future::ready(Ok(topic_id))).into();
    let events: stream::BoxStream<'static, _> =
        status_socket(input).await.map_err(|error| error.0)?.into();
    Ok(events.map_err(|error| error.0).into())
}

#[server(endpoint = "paper_status_stream", protocol = Websocket<JsonEncoding, JsonEncoding>)]
async fn status_socket(
    input: BoxedStream<TopicId, WireError>,
) -> Result<BoxedStream<PaperStatusEvent, WireError>, WireError> {
    let mut input = input;
    let state = state().map_err(WireError)?;
    // Leptos needs the initial return value before it can finish the upgrade.
    // Read the subscription frame only when the response stream is polled.
    let events = stream::once(async move {
        let topic_id = input.next().await.ok_or_else(|| {
            WireError(AppError::validation(
                "topic_id",
                "Send a topic to subscribe to.",
            ))
        })??;
        let events = topic_events(state, topic_id).await.map_err(WireError)?;
        let disconnect = async move { input.next().await };
        Ok::<_, WireError>(events.map_err(WireError).take_until(disconnect))
    })
    .try_flatten();
    Ok(events.into())
}

#[cfg(feature = "ssr")]
pub(crate) fn state() -> Result<AppState, AppError> {
    use_context().ok_or_else(|| internal("Get library state", "AppState context is missing"))
}

#[cfg(feature = "ssr")]
fn internal(operation: &str, error: impl std::fmt::Debug) -> AppError {
    static NEXT_INCIDENT: AtomicU64 = AtomicU64::new(1);
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let sequence = NEXT_INCIDENT.fetch_add(1, Ordering::Relaxed);
    let incident_id = format!("lib-{now:x}-{sequence:x}");
    tracing::error!(%incident_id, %operation, ?error, "Library operation failed");
    AppError::Internal { incident_id }
}

#[cfg(feature = "ssr")]
fn topic_name(name: &str) -> Result<TopicName, AppError> {
    if name.contains('\0') {
        return Err(AppError::validation("name", "Enter a valid topic name."));
    }
    Ok(TopicName::new(name)?)
}

#[cfg(feature = "ssr")]
fn topic_error(error: StoreError) -> AppError {
    match error {
        StoreError::Conflict { .. } => {
            AppError::validation("name", "A topic already uses that name.")
        }
        other => other.into(),
    }
}

#[cfg(feature = "ssr")]
fn import_error(error: ImportError) -> AppError {
    match error {
        ImportError::InvalidIdentifier => AppError::validation("identifier", error.to_string()),
        ImportError::NotFound => AppError::not_found("paper"),
        ImportError::Unavailable => AppError::ScholarlyUnavailable {
            r#source: "The scholarly lookup service".into(),
        },
        ImportError::Store(error) => error.into(),
        ImportError::Cleanup(error) => internal("Import PDF cleanup", error),
    }
}

#[cfg(feature = "ssr")]
async fn requeue_failed_paper(state: AppState, paper_id: PaperId) -> Result<(), AppError> {
    let papers = PaperRepo::new(state.db.clone());
    let paper = papers.get(paper_id).await?;
    // Claim the transition before exposing the queued work to the runner.
    let changed = state
        .db
        .call(move |db| {
            Ok(db.execute(
                "UPDATE paper SET status = 'processing', failure_reason = NULL, updated_at = ?1
                 WHERE id = ?2 AND status = 'failed'",
                (
                    timestamp::encode(OffsetDateTime::now_utc())?,
                    paper_id.get(),
                ),
            )?)
        })
        .await?;
    if changed == 0 {
        papers.get(paper_id).await?;
        return Err(AppError::validation(
            "status",
            "Only a failed paper can be retried.",
        ));
    }

    let jobs = JobRepo::new(state.db);
    let requeue = async {
        if jobs.retry_failed(paper_id).await? == 0 {
            jobs.enqueue(paper_id, JobStage::Extract).await?;
        }
        Ok::<_, StoreError>(())
    }
    .await;
    if let Err(error) = requeue {
        let error = AppError::from(error);
        papers
            .set_status(paper_id, PaperStatus::Failed, paper.failure_reason)
            .await?;
        return Err(error);
    }
    state.jobs_wake.notify_one();
    Ok(())
}

#[cfg(feature = "ssr")]
async fn paper_stage(
    jobs: &JobRepo,
    paper_id: PaperId,
    status: PaperStatus,
) -> Result<Option<JobStage>, StoreError> {
    let job = match status {
        PaperStatus::Processing => jobs
            .for_paper(paper_id)
            .await?
            .into_iter()
            .filter(|job| matches!(job.status, JobStatus::Running | JobStatus::Queued))
            .min_by_key(|job| (job.status != JobStatus::Running, job.id)),
        PaperStatus::Failed => jobs
            .for_paper(paper_id)
            .await?
            .into_iter()
            .rev()
            .find(|job| job.status == JobStatus::Failed),
        PaperStatus::MetadataOnly | PaperStatus::Ready => None,
    };
    Ok(job.map(|Job { stage, .. }| stage))
}

#[cfg(feature = "ssr")]
fn read_pages(path: PathBuf, limits: Limits) -> Result<Option<(Vec<PageText>, usize)>, AppError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(internal("Open extracted text", error)),
    };
    // Apply the same JSON budget as the extraction pipeline before decoding.
    let cap = limits
        .max_text_bytes
        .saturating_mul(2)
        .saturating_add(1024 * 1024);
    let mut bytes = Vec::new();
    file.take(cap.saturating_add(1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| internal("Read extracted text", error))?;
    if bytes.len() > cap {
        return Err(internal(
            "Read extracted text",
            "extraction cache exceeds its size limit",
        ));
    }
    let doc: ExtractedDocument =
        serde_json::from_slice(&bytes).map_err(|error| internal("Decode extracted text", error))?;
    if doc.pages.len() != doc.page_count as usize || doc.pages.len() > limits.max_pages {
        return Err(internal(
            "Read extracted text",
            "invalid extracted page count",
        ));
    }
    let mut pages = Vec::with_capacity(doc.pages.len());
    let mut char_count = 0;
    let mut text_bytes = 0;
    let mut has_previous_block = false;
    for (index, page) in doc.pages.into_iter().enumerate() {
        if page.number as usize != index + 1 {
            return Err(internal(
                "Read extracted text",
                "invalid extracted page order",
            ));
        }
        // The reader displays prose offsets. Original images have a separate preview.
        let mut prose = page
            .blocks
            .into_iter()
            .filter(|block| block.kind != extract::pdf::BlockKind::ImageRegion)
            .peekable();
        if has_previous_block && prose.peek().is_some() {
            char_count += 2;
        }
        let char_start = char_count;
        let mut text = String::new();
        for (index, block) in prose.enumerate() {
            text_bytes += block.text.len();
            if text_bytes > limits.max_text_bytes {
                return Err(internal(
                    "Read extracted text",
                    "extracted blocks exceed the text limit",
                ));
            }
            if index > 0 {
                text.push_str("\n\n");
            }
            text.push_str(&block.text);
            has_previous_block = true;
        }
        char_count += text.chars().count();
        pages.push(PageText {
            page: page.number,
            char_start,
            text,
        });
    }
    Ok(Some((pages, char_count)))
}

#[cfg(feature = "ssr")]
async fn topic_events(
    state: AppState,
    topic_id: TopicId,
) -> Result<stream::BoxStream<'static, Result<PaperStatusEvent, AppError>>, AppError> {
    let receiver = state.events.subscribe();
    TopicRepo::new(state.db.clone()).get(topic_id).await?;
    let events = stream::try_unfold((receiver, state.db), move |(mut receiver, db)| async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let paper_id = event.paper_id;
                    let is_member = db.call(move |conn| {
                        Ok(conn.query_row(
                            "SELECT EXISTS (SELECT 1 FROM topic_paper WHERE topic_id = ?1 AND paper_id = ?2)",
                            (topic_id.get(), paper_id.get()),
                            |row| row.get::<_, bool>(0),
                        )?)
                    }).await?;
                    if is_member {
                        return Ok(Some((event, (receiver, db))));
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return Ok(None),
            }
        }
    });
    Ok(events.boxed())
}
