//! One restartable ingestion stage per call. Job and paper status belong to the runner.

use std::{
    fs,
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use domain::{
    enums::{JobStage, MetadataSource},
    ids::PaperId,
};
use extract::{
    pdf::{ExtractError, ExtractedDocument, Limits},
    subprocess::{ChildCommand, extract_isolated},
};
use futures::future::BoxFuture;
use llm::traits::Embedder;
use store::{
    authors::AuthorRepo,
    db::StoreError,
    files::FileStore,
    papers::{MetadataUpdate, PaperRepo},
    passages::PassageRepo,
};
use tempfile::NamedTempFile;
use thiserror::Error;
use tokio::task::spawn_blocking;

use crate::{
    chunk::{self, ChunkConfig, ChunkError},
    embed::{EmbedConfig, embed_paper, embed_paper_local},
    metadata::MetadataResolver,
};

/// Child process and resource budgets for PDF extraction.
pub struct ExtractConfig {
    /// Executable and arguments, typically from [`ChildCommand::current`].
    pub command: ChildCommand,
    /// Local OCR checkpoint directory for the worker to load its model files.
    pub ocr_model_dir: Option<PathBuf>,
    /// File, page and text limits.
    pub limits: Limits,
    /// Deadline for a single extraction.
    pub timeout: Duration,
}

/// PDF extraction boundary. Production pipelines default to a child process.
pub trait Extractor: Send + Sync {
    /// Read one document under the configured limits.
    fn extract<'a>(
        &self,
        config: &'a ExtractConfig,
        path: &'a Path,
    ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>>;

    /// Read an inclusive range of original pages for resumable OCR.
    fn extract_window<'a>(
        &'a self,
        config: &'a ExtractConfig,
        path: &'a Path,
        pages: std::ops::RangeInclusive<u32>,
        models: Option<&'a Path>,
        timeout: Duration,
    ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
        crate::ocr_recovery::window(config, path, pages, models, timeout)
    }
}

struct Isolated;

impl Extractor for Isolated {
    fn extract<'a>(
        &self,
        config: &'a ExtractConfig,
        path: &'a Path,
    ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
        Box::pin(extract_isolated(
            config.command.clone(),
            path,
            &config.limits,
            config.timeout,
        ))
    }
}

/// A stage failure safe to display as a paper's failure reason.
#[derive(Debug, Error)]
pub enum StageError {
    /// OCR used its time slice after making durable progress.
    #[error("OCR progress saved. Processing will continue.")]
    OcrPending,
    /// The paper has no attached PDF, or its file disappeared.
    #[error("This paper has no PDF to process.")]
    MissingPdf,
    /// The isolated extractor rejected the PDF.
    #[error(transparent)]
    Extract(#[from] ExtractError),
    /// Passage splitting failed.
    #[error(transparent)]
    Chunk(#[from] ChunkError),
    /// A passage exceeds the embedding batch token budget.
    #[error("A passage in this paper is too long to embed.")]
    EmbeddingInputTooLong,
    /// The budget guard stopped a paid embedding call.
    #[error(
        "The monthly AI budget has been reached. Retry when more budget is available to resume processing."
    )]
    EmbeddingBudgetExceeded,
    /// The configured embedding service could not be used.
    #[error("The embedding service isn't available. Check the model provider key and retry.")]
    EmbeddingUnavailable,
    /// The provider response did not match the requested batch shape.
    #[error("The embedding service returned invalid results. Retry to continue processing.")]
    InvalidEmbeddings,
    /// A storage or worker operation failed.
    #[error("Something went wrong while processing this paper. Retry to try again.")]
    Processing,
}

impl StageError {
    /// Plain text for the job and paper failure fields.
    pub fn user_message(&self) -> String {
        self.to_string()
    }
}

impl From<StoreError> for StageError {
    fn from(error: StoreError) -> Self {
        // Database diagnostics can include values from the document.
        let kind = match error {
            StoreError::Sqlite(_) => "sqlite",
            StoreError::Migration { .. } => "migration",
            StoreError::NewerSchema { .. } => "newer schema",
            StoreError::Configuration { .. } => "configuration",
            StoreError::Poisoned => "poisoned lock",
            StoreError::TaskFailed(_) => "database task",
            StoreError::NotFound { entity } => entity,
            StoreError::Conflict { .. } => "conflict",
            StoreError::Corrupt { .. } => "corrupt record",
        };
        tracing::debug!(kind, "Ingestion store operation failed");
        Self::Processing
    }
}

impl From<io::Error> for StageError {
    fn from(error: io::Error) -> Self {
        tracing::debug!(kind = ?error.kind(), code = error.raw_os_error(), "Ingestion file operation failed");
        Self::Processing
    }
}

impl From<tokio::task::JoinError> for StageError {
    fn from(error: tokio::task::JoinError) -> Self {
        tracing::debug!(cancelled = error.is_cancelled(), "Ingestion worker stopped");
        Self::Processing
    }
}

/// Dependencies shared by independently scheduled ingestion stages.
pub struct Pipeline {
    papers: PaperRepo,
    files: FileStore,
    passages: PassageRepo,
    extract: ExtractConfig,
    extractor: Box<dyn Extractor>,
    resolver: Arc<MetadataResolver>,
    authors: AuthorRepo,
    extracted_dir: PathBuf,
    chunk_config: ChunkConfig,
    embedder: Arc<dyn Embedder>,
    embed_config: EmbedConfig,
    local_vectors: bool,
    ocr_disabled: Arc<AtomicBool>,
    graph_limit: usize,
}

impl Pipeline {
    /// Construct a pipeline that only parses PDFs in the extractor process.
    #[expect(
        clippy::too_many_arguments,
        reason = "The runner supplies each repository and stage configuration"
    )]
    pub fn new(
        papers: PaperRepo,
        files: FileStore,
        passages: PassageRepo,
        extract: ExtractConfig,
        resolver: Arc<MetadataResolver>,
        authors: AuthorRepo,
        extracted_dir: PathBuf,
        chunk_config: ChunkConfig,
        embedder: Arc<dyn Embedder>,
        embed_config: EmbedConfig,
    ) -> Self {
        Self {
            papers,
            files,
            passages,
            extract,
            extractor: Box::new(Isolated),
            resolver,
            authors,
            extracted_dir,
            chunk_config,
            embedder,
            embed_config,
            local_vectors: false,
            ocr_disabled: Arc::default(),
            graph_limit: 5,
        }
    }

    /// Configure the maximum similarity degree per paper.
    #[must_use]
    pub fn with_graph_limit(mut self, top_k: usize) -> Self {
        self.graph_limit = top_k;
        self
    }

    /// Read the workspace preference at the start of each extraction.
    #[must_use]
    pub fn with_ocr_disabled(mut self, disabled: Arc<AtomicBool>) -> Self {
        self.ocr_disabled = disabled;
        self
    }

    fn ocr_models(&self) -> Option<&Path> {
        self.extract
            .ocr_model_dir
            .as_deref()
            .filter(|_| !self.ocr_disabled.load(Ordering::Relaxed))
    }

    /// Use the selected model's isolated local vector index.
    #[must_use]
    pub fn with_local_vectors(mut self, enabled: bool) -> Self {
        self.local_vectors = enabled;
        self
    }

    /// Substitute an extractor, for example to process offline fixtures in tests.
    #[must_use]
    pub fn with_extractor(mut self, extractor: impl Extractor + 'static) -> Self {
        self.extractor = Box::new(extractor);
        self
    }

    pub(crate) async fn has_ocr_progress(&self, paper: PaperId) -> bool {
        self.ocr_models().is_some()
            && tokio::fs::try_exists(crate::ocr_recovery::path(&self.extracted_dir, paper))
                .await
                .unwrap_or(false)
    }

    /// Persist one stage and return its successor, or [`None`] after connection.
    /// Missing or damaged cached text restarts extraction so a retry can rebuild it.
    /// A missing model API key lets the embed stage advance with vectors still pending.
    ///
    /// # Errors
    /// Returns [`StageError`] for missing PDFs or failed extraction, chunking, embedding, or persistence.
    pub async fn run(
        &self,
        paper: PaperId,
        stage: JobStage,
    ) -> Result<Option<JobStage>, StageError> {
        use JobStage::*;
        let next = match stage {
            Extract => {
                self.extract_paper(paper).await?;
                Chunk
            }
            Chunk => {
                let Some(doc) = self.load(paper).await? else {
                    return Ok(Some(Extract));
                };
                self.index_text(paper, doc).await?;
                Metadata
            }
            Metadata => {
                let Some(doc) = self.load(paper).await? else {
                    return Ok(Some(Extract));
                };
                let mut resolved = self.resolver.resolve(&doc).await;
                let works = std::mem::take(&mut resolved.referenced_works);
                self.resolver
                    .apply(&self.papers, &self.authors, paper, resolved)
                    .await?;
                crate::connect::save_works(self.papers.db(), paper, works).await?;
                // A Metadata job queued by 045 may still need its first chunking pass.
                if self.passages.count_for_paper(paper).await? == 0 {
                    self.index_text(paper, doc).await?;
                }
                Embed
            }
            Embed => {
                if self.local_vectors {
                    let result = embed_paper_local(
                        self.embedder.as_ref(),
                        &self.passages,
                        paper,
                        &self.embed_config,
                    )
                    .await;
                    // The text index remains available while the optional local server is offline.
                    if let Err(error) = result {
                        if self.papers.get(paper).await?.status == domain::enums::PaperStatus::Ready
                        {
                            return Err(error);
                        }
                        tracing::warn!(paper_id = %paper, model = %self.embed_config.model, "Embedding failed. Keyword indexing is available.");
                    }
                } else {
                    embed_paper(
                        self.embedder.as_ref(),
                        &self.passages,
                        paper,
                        &self.embed_config,
                    )
                    .await?;
                }
                // A backfill job finishes after Embed, unlike first-time ingestion.
                if self.papers.get(paper).await?.status == domain::enums::PaperStatus::Ready {
                    crate::connect::refresh_paper(self.papers.db(), paper, self.graph_limit)
                        .await?;
                }
                References
            }
            References => {
                let Some(doc) = self.load(paper).await? else {
                    return Ok(Some(Extract));
                };
                crate::connect::references(self.papers.db(), paper, doc).await?;
                Connect
            }
            Connect => {
                crate::connect::refresh_paper(self.papers.db(), paper, self.graph_limit).await?;
                return Ok(None);
            }
        };
        Ok(Some(next))
    }

    async fn index_text(&self, paper: PaperId, doc: ExtractedDocument) -> Result<(), StageError> {
        let config = self.chunk_config;
        let passages = spawn_blocking(move || chunk::chunk(&doc, &config)).await??;
        self.passages.replace_for_paper(paper, passages).await?;
        Ok(())
    }

    async fn extract_paper(&self, paper: PaperId) -> Result<(), StageError> {
        let path = self
            .files
            .path_for(paper)
            .await?
            .ok_or(StageError::MissingPdf)?;
        if !tokio::fs::try_exists(&path).await? {
            return Err(StageError::MissingPdf);
        }
        let checkpoint = crate::ocr_recovery::path(&self.extracted_dir, paper);
        let doc = if let Some(models) = self.ocr_models() {
            let outcome = crate::ocr_recovery::recover(
                self.extractor.as_ref(),
                &self.extract,
                &path,
                models,
                &checkpoint,
                extract::pdf::OCR_WINDOW_SIZE,
            )
            .await;
            if matches!(outcome, Err(StageError::Extract(ExtractError::NoText))) {
                let no_text = checkpoint.clone();
                spawn_blocking(move || crate::ocr_recovery::remove(&no_text)).await??;
            }
            outcome?
        } else {
            self.extractor.extract(&self.extract, &path).await?
        };
        let page_count = Some(doc.page_count);
        let dir = self.extracted_dir.clone();
        spawn_blocking(move || save(&dir, paper, &doc)).await??;
        spawn_blocking(move || crate::ocr_recovery::remove(&checkpoint)).await??;
        self.papers
            .apply_metadata(
                paper,
                MetadataUpdate {
                    page_count,
                    ..Default::default()
                },
                MetadataSource::Pdf,
            )
            .await?;
        Ok(())
    }

    async fn load(&self, paper: PaperId) -> Result<Option<ExtractedDocument>, StageError> {
        let path = extracted_path(&self.extracted_dir, paper);
        let limits = self.extract.limits.clone();
        spawn_blocking(move || {
            let file = match fs::File::open(path) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            // Match the subprocess JSON budget, even if the file changed after extraction.
            let cap = limits
                .max_text_bytes
                .saturating_mul(2)
                .saturating_add(1024 * 1024);
            let mut bytes = Vec::new();
            file.take(cap.saturating_add(1) as u64)
                .read_to_end(&mut bytes)?;
            if bytes.len() > cap {
                return Ok(None);
            }
            let Ok(doc) = serde_json::from_slice::<ExtractedDocument>(&bytes) else {
                return Ok(None);
            };
            let text_bytes = doc
                .pages
                .iter()
                .flat_map(|p| &p.blocks)
                .map(|b| b.text.len())
                .sum::<usize>();
            if text_bytes == 0
                || text_bytes > limits.max_text_bytes
                || doc.pages.is_empty()
                || doc.pages.len() != doc.page_count as usize
                || doc.pages.len() > limits.max_pages
                || doc
                    .pages
                    .iter()
                    .enumerate()
                    .any(|(i, p)| p.number as usize != i + 1)
            {
                return Ok(None);
            }
            Ok(Some(doc))
        })
        .await?
    }
}

fn extracted_path(dir: &Path, paper: PaperId) -> PathBuf {
    dir.join(format!("{paper}.json"))
}

fn save(dir: &Path, paper: PaperId, doc: &ExtractedDocument) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    {
        let mut writer = BufWriter::new(&mut temp);
        serde_json::to_writer(&mut writer, doc)?;
        writer.flush()?;
    }
    temp.persist(extracted_path(dir, paper))
        .map_err(|e| e.error)?;
    Ok(())
}

/// Remove cached text during paper deletion. An absent cache is already removed.
///
/// # Errors
/// Returns the filesystem error if deletion fails for another reason.
pub fn remove_extracted(extracted_dir: &Path, paper: PaperId) -> io::Result<()> {
    crate::ocr_recovery::remove(&extracted_path(extracted_dir, paper))?;
    crate::ocr_recovery::remove(&crate::ocr_recovery::path(extracted_dir, paper))
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::enums::{JobStage::*, PaperStatus};
    use extract::pdf::extract_pdf;
    use llm::stub::{HashEmbedder, StubLanguageModel};
    use scholar::fixture::FixtureScholarlySource;
    use store::{db::Db, papers::NewPaper};

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
    const VALID: &str = "generated/valid-3pages.pdf";

    struct FixtureExtractor;

    #[derive(Default)]
    struct WindowRecorder {
        calls: std::sync::Mutex<Vec<(u32, u32)>>,
        truncate: bool,
        timeout: bool,
    }

    impl Extractor for WindowRecorder {
        fn extract<'a>(
            &self,
            _: &'a ExtractConfig,
            _: &'a Path,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            Box::pin(async {
                let mut doc = ExtractedDocument {
                    page_count: 8,
                    ..Default::default()
                };
                for number in 1..=8 {
                    let mut blocks = vec![];
                    if number == 6 {
                        blocks.push(extract::pdf::TextBlock {
                            kind: extract::pdf::BlockKind::Body,
                            text: "Preserve this original native text with enough characters."
                                .into(),
                        });
                    }
                    doc.pages
                        .push(extract::pdf::ExtractedPage { number, blocks });
                }
                Ok(doc)
            })
        }

        fn extract_window<'a>(
            &'a self,
            _: &'a ExtractConfig,
            _: &'a Path,
            pages: std::ops::RangeInclusive<u32>,
            _: Option<&'a Path>,
            _: Duration,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .map_err(|_| ExtractError::Crashed)?
                    .push((*pages.start(), *pages.end()));
                if self.timeout && pages.start() != pages.end() {
                    return Err(ExtractError::Timeout { secs: 1 });
                }
                let mut doc = ExtractedDocument {
                    page_count: 8,
                    ..Default::default()
                };
                for number in pages {
                    doc.pages.push(extract::pdf::ExtractedPage {
                        number,
                        blocks: vec![extract::pdf::TextBlock {
                            kind: extract::pdf::BlockKind::Body,
                            text: format!("Recovered a searchable line from image number {number}"),
                        }],
                    });
                }
                if self.truncate {
                    doc.pages.pop();
                }
                Ok(doc)
            })
        }
    }

    #[tokio::test]
    async fn ocr_batches_only_consecutive_sparse_pages_and_retries_slow_groups() -> TestResult {
        for timeout in [false, true] {
            let dir = tempfile::tempdir()?;
            let (pipeline, _) = setup(dir.path(), None).await?;
            let worker = WindowRecorder {
                timeout,
                ..Default::default()
            };
            let checkpoint = dir.path().join("checkpoint");
            let doc = crate::ocr_recovery::recover(
                &worker,
                &pipeline.extract,
                Path::new("test.pdf"),
                Path::new("models"),
                &checkpoint,
                4,
            )
            .await?;
            let calls = worker.calls.into_inner().map_err(|_| "worker failed")?;
            if timeout {
                assert_eq!(
                    calls,
                    [
                        (1, 4),
                        (1, 1),
                        (2, 2),
                        (3, 3),
                        (4, 4),
                        (5, 5),
                        (7, 7),
                        (8, 8)
                    ]
                );
            } else {
                assert_eq!(calls, [(1, 4), (5, 5), (7, 8)]);
            }
            assert!(doc.pages[5].blocks[0].text.starts_with("Preserve"));
            assert!(doc.pages[7].blocks[0].text.ends_with("number 8"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn incomplete_ocr_window_never_advances_checkpoint() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (pipeline, _) = setup(dir.path(), None).await?;
        let worker = WindowRecorder {
            truncate: true,
            ..Default::default()
        };
        let checkpoint = dir.path().join("checkpoint");
        let result = crate::ocr_recovery::recover(
            &worker,
            &pipeline.extract,
            Path::new("test.pdf"),
            Path::new("models"),
            &checkpoint,
            4,
        )
        .await;
        assert!(matches!(
            result,
            Err(StageError::Extract(ExtractError::Malformed))
        ));
        assert!(!checkpoint.exists());
        Ok(())
    }

    struct InterruptedOcr(std::sync::Mutex<Vec<u32>>);

    impl Extractor for InterruptedOcr {
        fn extract<'a>(
            &self,
            _: &'a ExtractConfig,
            _: &'a Path,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            Box::pin(async { Err(ExtractError::NoText) })
        }

        fn extract_window<'a>(
            &'a self,
            _: &'a ExtractConfig,
            _: &'a Path,
            pages: std::ops::RangeInclusive<u32>,
            models: Option<&'a Path>,
            _: Duration,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            Box::pin(async move {
                let mut calls = self.0.lock().map_err(|_| ExtractError::Crashed)?;
                if models.is_some() {
                    if pages.start() == &1 && pages.end() != &1 {
                        return Err(ExtractError::Timeout { secs: 1 });
                    }
                    calls.push(*pages.start());
                    if calls.as_slice() == [1, 2] {
                        return Err(ExtractError::Timeout { secs: 1 });
                    }
                    if calls.iter().filter(|n| **n == 1).count() > 1 {
                        return Err(ExtractError::Malformed);
                    }
                }
                Ok(ExtractedDocument {
                    page_count: 3,
                    pages: pages.map(|page| extract::pdf::ExtractedPage {
                        number: page,
                        blocks: models.map(|_| vec![extract::pdf::TextBlock {
                            text: format!("recovered{} a long phrase from the original image on this page", page),
                            kind: extract::pdf::BlockKind::Body,
                        }]).unwrap_or_default(),
                    }).collect(),
                    ..Default::default()
                })
            })
        }
    }

    #[tokio::test]
    async fn retry_resumes_completed_ocr_and_indexes_original_page_numbers() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (mut pipeline, paper) = setup(dir.path(), Some(VALID)).await?;
        pipeline.extract.ocr_model_dir = Some(dir.path().join("models"));
        let pipeline = pipeline.with_extractor(InterruptedOcr(std::sync::Mutex::new(Vec::new())));
        assert!(matches!(
            pipeline.run(paper, Extract).await,
            Err(StageError::OcrPending)
        ));
        let checkpoint = crate::ocr_recovery::path(&pipeline.extracted_dir, paper);
        assert!(checkpoint.is_file());
        let db = pipeline.papers.db().clone();
        let jobs = store::jobs::JobRepo::new(db.clone());
        let job = jobs.enqueue(paper, Extract).await?;
        assert_eq!(
            jobs.claim_next().await?.map(|claimed| claimed.id),
            Some(job)
        );
        let pipeline = Arc::new(pipeline);
        let runner = crate::runner::Runner::new(
            jobs.clone(),
            PaperRepo::new(db),
            pipeline.clone(),
            1,
            tokio::sync::broadcast::channel(8).0,
            Arc::new(tokio::sync::Notify::new()),
        );
        runner.recover().await?;
        assert_eq!(
            jobs.claim_next().await?.map(|claimed| claimed.id),
            Some(job)
        );
        assert_eq!(pipeline.run(paper, Extract).await?, Some(Chunk));
        assert!(!checkpoint.exists());
        assert_eq!(pipeline.run(paper, Chunk).await?, Some(Metadata));
        assert_eq!(pipeline.run(paper, Chunk).await?, Some(Metadata));
        let passages = pipeline
            .papers
            .db()
            .call(|db| {
                let mut query = db.prepare(
                    "SELECT p.page_start, p.page_end FROM passage_fts
                     JOIN passage p ON passage_fts.rowid = p.id WHERE passage_fts MATCH 'recovered2'",
                )?;
                query
                    .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(Into::into)
            })
            .await?;
        assert_eq!(passages.len(), 1);
        assert!(
            passages
                .iter()
                .all(|(start, end)| (*start..=*end).contains(&2))
        );
        Ok(())
    }

    impl Extractor for FixtureExtractor {
        fn extract<'a>(
            &self,
            config: &'a ExtractConfig,
            path: &'a Path,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            Box::pin(async move { extract_pdf(path, &config.limits) })
        }
    }

    async fn setup(root: &Path, fixture: Option<&str>) -> TestResult<(Pipeline, PaperId)> {
        let db = Db::open_in_memory()?;
        let papers = PaperRepo::new(db.clone());
        let paper = papers
            .insert(NewPaper::new(
                "upload",
                PaperStatus::Processing,
                MetadataSource::Llm,
            ))
            .await?;
        let files = FileStore::new(db.clone(), root.join("files"));
        if let Some(name) = fixture {
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/pdf")
                .join(name);
            let upload = root.join("upload");
            let size = fs::copy(source, &upload)?;
            files
                .store_file(paper, &upload, &"a".repeat(64), "test.pdf", size)
                .await?;
        }
        let response = serde_json::json!({
            "title":"PAGE ONE ALPHA", "authors":[], "year":null, "abstract":null
        });
        let model = StubLanguageModel::new()
            .with_json(response.clone())
            .with_json(response);
        let resolver = MetadataResolver::new(
            vec![Arc::new(FixtureScholarlySource)],
            Arc::new(model),
            "test".into(),
        );
        let mut pipeline = Pipeline::new(
            papers,
            files,
            PassageRepo::new(db.clone()),
            ExtractConfig {
                command: ChildCommand::current()?,
                ocr_model_dir: None,
                limits: Limits::default(),
                timeout: Duration::from_secs(120),
            },
            Arc::new(resolver),
            AuthorRepo::new(db),
            root.join("extracted"),
            ChunkConfig::default(),
            Arc::new(HashEmbedder),
            EmbedConfig {
                model: "test".into(),
            },
        );
        pipeline.extractor = Box::new(FixtureExtractor);
        Ok((pipeline, paper))
    }

    #[tokio::test]
    async fn stages_can_be_replayed_without_duplicate_passages_or_temp_files() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (pipeline, paper) = setup(dir.path(), Some(VALID)).await?;
        let mut previous = None;
        for _ in 0..2 {
            let mut next = Some(Extract);
            for stage in [Extract, Chunk, Metadata, Embed, References, Connect] {
                assert_eq!(next, Some(stage));
                next = pipeline.run(paper, stage).await?;
            }
            assert_eq!(next, None);
            let stored = pipeline.papers.get(paper).await?;
            assert_eq!(stored.page_count, Some(3));
            assert_eq!(stored.title, "PAGE ONE ALPHA");
            let passages = pipeline.passages.for_paper(paper).await?;
            for (marker, page) in [
                ("PAGE ONE ALPHA", 1),
                ("PAGE TWO BETA", 2),
                ("PAGE THREE GAMMA", 3),
            ] {
                assert!(passages.iter().any(
                    |p| p.text.contains(marker) && (p.page_start..=p.page_end).contains(&page)
                ));
            }
            let content: Vec<_> = passages
                .into_iter()
                .map(|p| (p.ordinal, p.page_start, p.page_end, p.text))
                .collect();
            if let Some(first) = previous.replace(content.clone()) {
                assert_eq!(first, content);
            }
            assert_eq!(fs::read_dir(&pipeline.extracted_dir)?.count(), 1);
        }
        remove_extracted(&pipeline.extracted_dir, paper)?;
        remove_extracted(&pipeline.extracted_dir, paper)?;
        assert_eq!(fs::read_dir(&pipeline.extracted_dir)?.count(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn missing_and_corrupt_cache_restart_extraction() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (pipeline, paper) = setup(dir.path(), Some(VALID)).await?;
        assert_eq!(pipeline.run(paper, Metadata).await?, Some(Extract));
        pipeline.run(paper, Extract).await?;
        let path = pipeline.extracted_dir.join(format!("{paper}.json"));
        fs::write(path, b"{broken")?;
        for stage in [Metadata, Chunk] {
            assert_eq!(pipeline.run(paper, stage).await?, Some(Extract));
        }
        pipeline.run(paper, Extract).await?;
        assert_eq!(pipeline.run(paper, Metadata).await?, Some(Embed));
        assert!(pipeline.passages.count_for_paper(paper).await? > 0);
        Ok(())
    }

    #[tokio::test]
    async fn encrypted_pdf_preserves_extractor_message() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (pipeline, paper) = setup(dir.path(), Some("encrypted.pdf")).await?;
        let error = pipeline.run(paper, Extract).await.unwrap_err();
        assert_eq!(error.user_message(), ExtractError::Encrypted.to_string());
        assert!(!pipeline.extracted_dir.exists());
        Ok(())
    }

    #[tokio::test]
    async fn missing_record_or_file_has_a_plain_failure_reason() -> TestResult {
        for fixture in [None, Some(VALID)] {
            let dir = tempfile::tempdir()?;
            let (pipeline, paper) = setup(dir.path(), fixture).await?;
            if let Some(path) = pipeline.files.path_for(paper).await? {
                fs::remove_file(path)?;
            }
            let error = pipeline.run(paper, Extract).await.unwrap_err();
            assert_eq!(error.user_message(), "This paper has no PDF to process.");
        }
        Ok(())
    }

    #[tokio::test]
    async fn failed_rename_cleans_temp_file_and_hides_io_details() -> TestResult {
        let dir = tempfile::tempdir()?;
        let (pipeline, paper) = setup(dir.path(), Some(VALID)).await?;
        let destination = extracted_path(&pipeline.extracted_dir, paper);
        fs::create_dir_all(&destination)?;
        let error = pipeline.run(paper, Extract).await.unwrap_err();
        assert_eq!(
            error.user_message(),
            "Something went wrong while processing this paper. Retry to try again."
        );
        assert_eq!(fs::read_dir(&pipeline.extracted_dir)?.count(), 1);
        assert!(destination.is_dir());
        assert_eq!(pipeline.papers.get(paper).await?.page_count, None);
        Ok(())
    }
}
