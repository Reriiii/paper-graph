//! Bounded supervisor for the durable ingestion queue.

use std::{collections::HashMap, sync::Arc, time::Duration};

use domain::{
    dto::PaperStatusEvent,
    enums::{JobStage, PaperStatus},
};
use store::{
    db::StoreError,
    jobs::{Job, JobRepo},
    papers::PaperRepo,
};
use tokio::{
    sync::{Notify, Semaphore, broadcast},
    task::{Id, JoinError, JoinHandle, JoinSet},
    time::{sleep, timeout},
};

use crate::pipeline::{Pipeline, StageError};

const INTERRUPTED: &str = "Processing was interrupted. Retry to continue.";
const EXHAUSTED: &str = "This paper could not be processed. Retry to try again.";
type StageResult = Result<Option<JobStage>, StageError>;

/// Executes queued ingestion stages and publishes persisted status changes.
pub struct Runner {
    jobs: JobRepo,
    papers: PaperRepo,
    pipeline: Arc<Pipeline>,
    concurrency: usize,
    events: broadcast::Sender<PaperStatusEvent>,
    wake: Arc<Notify>,
}

impl Runner {
    /// Construct a supervisor with one to eight concurrent stages.
    #[must_use]
    pub fn new(
        jobs: JobRepo,
        papers: PaperRepo,
        pipeline: Arc<Pipeline>,
        concurrency: usize,
        events: broadcast::Sender<PaperStatusEvent>,
        wake: Arc<Notify>,
    ) -> Self {
        Self {
            jobs,
            papers,
            pipeline,
            concurrency: concurrency.clamp(1, 8),
            events,
            wake,
        }
    }

    /// Recover interrupted work before starting the supervisor.
    ///
    /// # Errors
    /// Returns a store error if the queue or paper update failed.
    pub async fn recover(&self) -> Result<(), StoreError> {
        for job in self.jobs.running_extractions().await? {
            if self.pipeline.has_ocr_progress(job.paper_id).await {
                self.jobs.yield_after_progress(job.id).await?;
            }
        }
        self.jobs.mark_interrupted().await?;
        self.papers.fail_stranded(INTERRUPTED).await
    }

    /// Queue embedding backfill after recovery when an OpenAI key is configured.
    /// Backfill runs only the embed stage and keeps papers ready even if embedding fails.
    /// Returns the number of new jobs.
    ///
    /// # Errors
    /// Returns a store error if the queue update fails.
    pub async fn backfill_embeddings(&self) -> Result<usize, StoreError> {
        self.backfill_vectors(None).await
    }

    /// Queue backfill for the selected local model or the legacy OpenAI index.
    ///
    /// # Errors
    /// Returns a storage error if the job queue cannot be updated.
    pub async fn backfill_vectors(&self, local_model: Option<&str>) -> Result<usize, StoreError> {
        let queued = self.jobs.enqueue_model_backfill(local_model).await?;
        if queued > 0 {
            self.wake.notify_one();
        }
        Ok(queued)
    }

    /// Run until shutdown, allowing ten seconds for outstanding stages to finish.
    pub fn spawn(self, shutdown: impl Future<Output = ()> + Send + 'static) -> JoinHandle<()> {
        tokio::spawn(async move {
            tokio::pin!(shutdown);
            let permits = Arc::new(Semaphore::new(self.concurrency));
            let mut stages = JoinSet::new();
            let mut active = HashMap::new();
            let mut idle = false;
            loop {
                tokio::select! {
                    biased;
                    () = &mut shutdown => break,
                    Some(result) = stages.join_next_with_id(), if !stages.is_empty() => {
                        self.complete(&mut active, result).await;
                    }
                    Ok(permit) = permits.clone().acquire_owned(), if !idle => {
                        // A claim can commit even when its future is dropped. Never cancel it.
                        match self.jobs.claim_next().await {
                            Ok(Some(job)) => {
                                let pipeline = self.pipeline.clone();
                                let handle = stages.spawn(async move {
                                    let _permit = permit;
                                    pipeline.run(job.paper_id, job.stage).await
                                });
                                active.insert(handle.id(), job);
                            }
                            Ok(None) => idle = true,
                            Err(_) => {
                                tracing::error!("Could not claim ingestion job");
                                idle = true;
                            }
                        }
                    }
                    () = self.wake.notified(), if idle => idle = false,
                    () = sleep(Duration::from_secs(1)), if idle => idle = false,
                }
            }
            // Dropping the set aborts overdue stages. Recovery handles their running rows.
            let _ = timeout(Duration::from_secs(10), async {
                while let Some(result) = stages.join_next_with_id().await {
                    self.complete(&mut active, result).await;
                }
            })
            .await;
        })
    }

    async fn complete(&self, active: &mut HashMap<Id, Job>, result: Joined) {
        let (id, outcome) = match result {
            Ok(pair) => pair,
            Err(error) => (error.id(), Err(error.into())),
        };
        let Some(job) = active.remove(&id) else {
            return;
        };
        if self.persist(&job, outcome).await.is_err() {
            tracing::error!(job = job.id.get(), "Could not persist ingestion outcome");
        }
    }

    async fn persist(&self, job: &Job, outcome: StageResult) -> Result<(), StoreError> {
        let paper_id = job.paper_id;
        if job.stage == JobStage::Embed
            && self.papers.get(paper_id).await?.status == PaperStatus::Ready
        {
            // Backfill runs only the embed stage and keeps the paper searchable even on failure.
            // The pipeline refreshes similarities in this stage for ready papers.
            return match outcome {
                Ok(_) => self.jobs.finish(job.id).await,
                Err(error) => self.jobs.fail(job.id, &error.user_message()).await,
            };
        }
        let failure_reason = match outcome {
            Err(StageError::OcrPending) if job.stage == JobStage::Extract => {
                self.jobs.yield_after_progress(job.id).await?;
                self.wake.notify_one();
                return Ok(());
            }
            Ok(Some(JobStage::Extract))
                if self
                    .jobs
                    .for_paper(paper_id)
                    .await?
                    .iter()
                    .filter(|j| j.stage == JobStage::Extract)
                    .count()
                    >= 3 =>
            {
                Some(EXHAUSTED.to_owned())
            }
            Ok(Some(stage)) => {
                self.jobs.finish(job.id).await?;
                self.jobs.enqueue(paper_id, stage).await?;
                let _ = self.events.send(PaperStatusEvent {
                    paper_id,
                    status: PaperStatus::Processing,
                    stage,
                    failure_reason: None,
                });
                self.wake.notify_one();
                return Ok(());
            }
            Ok(None) => None,
            Err(error) => Some(error.user_message()),
        };
        let status = if let Some(reason) = &failure_reason {
            self.jobs.fail(job.id, reason).await?;
            PaperStatus::Failed
        } else {
            self.jobs.finish(job.id).await?;
            PaperStatus::Ready
        };
        self.papers
            .set_status(paper_id, status, failure_reason.clone())
            .await?;
        let _ = self.events.send(PaperStatusEvent {
            paper_id,
            status,
            stage: job.stage,
            failure_reason,
        });
        Ok(())
    }
}

type Joined = Result<(Id, StageResult), JoinError>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        embed::EmbedConfig,
        metadata::MetadataResolver,
        pipeline::{ExtractConfig, Extractor},
    };
    use domain::{
        enums::{JobStage::*, JobStatus, MetadataSource},
        ids::PaperId,
    };
    use extract::{
        pdf::{ExtractError, ExtractedDocument, Limits, extract_pdf},
        subprocess::ChildCommand,
    };
    use futures::future::BoxFuture;
    use llm::{
        stub::{HashEmbedder, StubLanguageModel},
        traits::{Embedder, EmbeddingRequest, EmbeddingResponse, ModelError},
    };
    use scholar::fixture::FixtureScholarlySource;
    use std::{
        path::Path,
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
    };
    use store::{
        authors::AuthorRepo,
        db::Db,
        embedding::EMBEDDING_DIMS,
        files::FileStore,
        papers::NewPaper,
        passages::{NewPassage, PassageRepo},
    };
    use tokio::sync::oneshot;

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
    const WAIT: Duration = Duration::from_secs(5);

    #[derive(Default)]
    struct Counts {
        active: AtomicUsize,
        peak: AtomicUsize,
    }

    enum Fake {
        Pdf,
        Panic,
        Slow(Arc<Counts>),
        Hung(Arc<Notify>),
    }

    impl Extractor for Fake {
        fn extract<'a>(
            &self,
            config: &'a ExtractConfig,
            path: &'a Path,
        ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
            match self {
                Self::Pdf => Box::pin(async move { extract_pdf(path, &config.limits) }),
                Self::Panic => Box::pin(async { panic!("simulated extractor panic") }),
                Self::Hung(started) => {
                    started.notify_one();
                    Box::pin(std::future::pending())
                }
                Self::Slow(counts) => {
                    let counts = counts.clone();
                    Box::pin(async move {
                        let active = counts.active.fetch_add(1, SeqCst) + 1;
                        counts.peak.fetch_max(active, SeqCst);
                        sleep(Duration::from_millis(100)).await;
                        counts.active.fetch_sub(1, SeqCst);
                        Err(ExtractError::Timeout { secs: 1 })
                    })
                }
            }
        }
    }

    struct FailingEmbedder(ModelError);

    impl Embedder for FailingEmbedder {
        fn embed<'a>(
            &'a self,
            _: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            Box::pin(async { Err(self.0.clone()) })
        }
    }

    #[derive(Default)]
    struct GatedEmbedder {
        started: Arc<Notify>,
        release: Arc<Notify>,
    }

    impl Embedder for GatedEmbedder {
        fn embed<'a>(
            &'a self,
            request: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            Box::pin(async move {
                self.started.notify_one();
                self.release.notified().await;
                HashEmbedder.embed(request).await
            })
        }
    }

    fn passage(ordinal: i64, is_reference: bool) -> NewPassage {
        let text = "Fixture passage";
        NewPassage {
            ordinal,
            page_start: 1,
            page_end: 1,
            char_start: 0,
            char_end: text.len() as i64,
            section: None,
            text: text.into(),
            is_reference,
        }
    }

    struct Library {
        db: Db,
        dir: tempfile::TempDir,
        events: broadcast::Receiver<PaperStatusEvent>,
    }

    impl Library {
        fn setup(fake: Fake, concurrency: usize) -> TestResult<(Self, Runner)> {
            Self::with_embedder(fake, concurrency, HashEmbedder)
        }

        fn with_embedder(
            fake: Fake,
            concurrency: usize,
            embedder: impl Embedder + 'static,
        ) -> TestResult<(Self, Runner)> {
            let db = Db::open_in_memory()?;
            let dir = tempfile::tempdir()?;
            let papers = PaperRepo::new(db.clone());
            let pipeline = Pipeline::new(
                papers.clone(),
                FileStore::new(db.clone(), dir.path().join("files")),
                PassageRepo::new(db.clone()),
                ExtractConfig {
                    command: ChildCommand::current()?,
                    ocr_model_dir: None,
                    limits: Limits::default(),
                    timeout: WAIT,
                },
                Arc::new(MetadataResolver::new(
                    vec![Arc::new(FixtureScholarlySource)],
                    Arc::new(StubLanguageModel::new()),
                    "stub".into(),
                )),
                AuthorRepo::new(db.clone()),
                dir.path().join("extracted"),
                Default::default(),
                Arc::new(embedder),
                EmbedConfig {
                    model: "stub".into(),
                },
            )
            .with_extractor(fake);
            let (tx, events) = broadcast::channel(32);
            let runner = Runner::new(
                JobRepo::new(db.clone()),
                papers,
                Arc::new(pipeline),
                concurrency,
                tx,
                Arc::default(),
            );
            Ok((Self { db, dir, events }, runner))
        }

        async fn paper(&self) -> TestResult<PaperId> {
            Ok(PaperRepo::new(self.db.clone())
                .insert(NewPaper::new(
                    "Upload",
                    PaperStatus::Processing,
                    MetadataSource::Llm,
                ))
                .await?)
        }

        async fn upload(&self) -> TestResult<PaperId> {
            let id = self.paper().await?;
            let temp = self.dir.path().join("upload");
            let size = std::fs::copy(
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../fixtures/pdf/generated/valid-3pages.pdf"
                ),
                &temp,
            )?;
            FileStore::new(self.db.clone(), self.dir.path().join("files"))
                .store_file(id, &temp, &format!("{:064x}", id.get()), "paper.pdf", size)
                .await?;
            JobRepo::new(self.db.clone()).enqueue(id, Extract).await?;
            Ok(id)
        }

        async fn event(&mut self) -> TestResult<PaperStatusEvent> {
            Ok(timeout(WAIT, self.events.recv()).await??)
        }

        async fn terminal_event(&mut self) -> TestResult<PaperStatusEvent> {
            loop {
                let event = self.event().await?;
                if event.status != PaperStatus::Processing {
                    return Ok(event);
                }
            }
        }
    }

    fn start(runner: Runner) -> (oneshot::Sender<()>, JoinHandle<()>) {
        let (stop, stopped) = oneshot::channel();
        (
            stop,
            runner.spawn(async move {
                let _ = stopped.await;
            }),
        )
    }

    #[tokio::test]
    async fn publishes_stages_in_order_and_shuts_down() -> TestResult {
        let (mut lib, runner) = Library::setup(Fake::Pdf, 2)?;
        let paper = lib.upload().await?;
        let (stop, worker) = start(runner);
        for stage in [Chunk, Metadata, Embed, References, Connect] {
            let event = lib.event().await?;
            assert_eq!(
                (event.paper_id, event.status, event.stage),
                (paper, PaperStatus::Processing, stage)
            );
        }
        let event = lib.event().await?;
        assert_eq!((event.paper_id, event.status), (paper, PaperStatus::Ready));
        assert_eq!(
            PaperRepo::new(lib.db.clone()).get(paper).await?.status,
            PaperStatus::Ready
        );
        let passages = PassageRepo::new(lib.db.clone()).for_paper(paper).await?;
        assert!(passages.iter().any(|passage| passage.embedding.is_some()));
        assert!(
            passages.iter().any(
                |passage| passage.section.as_deref() == Some(domain::dto::IMAGE_REGION_SECTION)
            )
        );
        for passage in passages {
            let expected = (!passage.is_reference
                && passage.section.as_deref() != Some(domain::dto::IMAGE_REGION_SECTION))
            .then_some(EMBEDDING_DIMS);
            assert_eq!(passage.embedding.as_ref().map(Vec::len), expected);
        }
        assert!(stop.send(()).is_ok());
        timeout(WAIT, worker).await??;
        Ok(())
    }

    #[tokio::test]
    async fn missing_api_key_leaves_new_paper_ready_without_vectors() -> TestResult {
        let (mut lib, runner) =
            Library::with_embedder(Fake::Pdf, 1, FailingEmbedder(ModelError::MissingApiKey))?;
        let id = lib.upload().await?;
        let (stop, worker) = start(runner);

        let event = lib.terminal_event().await?;
        assert_eq!(
            (event.paper_id, event.status, event.stage),
            (id, PaperStatus::Ready, Connect)
        );
        let paper = PaperRepo::new(lib.db.clone()).get(id).await?;
        assert_eq!(paper.status, PaperStatus::Ready);
        assert_eq!(paper.failure_reason, None);
        let passages = PassageRepo::new(lib.db.clone()).for_paper(id).await?;
        assert!(passages.iter().any(|passage| !passage.is_reference));
        assert!(passages.iter().all(|passage| passage.embedding.is_none()));
        assert!(stop.send(()).is_ok());
        timeout(WAIT, worker).await??;
        Ok(())
    }

    #[tokio::test]
    async fn unauthorized_embedding_fails_ingestion_with_plain_message() -> TestResult {
        let (mut lib, runner) =
            Library::with_embedder(Fake::Pdf, 1, FailingEmbedder(ModelError::Unauthorized))?;
        let id = lib.upload().await?;
        let (stop, worker) = start(runner);

        let event = lib.terminal_event().await?;
        assert_eq!(
            (event.paper_id, event.status, event.stage),
            (id, PaperStatus::Failed, Embed)
        );
        let paper = PaperRepo::new(lib.db.clone()).get(id).await?;
        assert_eq!(paper.status, PaperStatus::Failed);
        assert_eq!(
            paper.failure_reason.as_deref(),
            Some("The embedding service isn't available. Check the model provider key and retry.")
        );
        assert_eq!(event.failure_reason, paper.failure_reason);
        assert!(stop.send(()).is_ok());
        timeout(WAIT, worker).await??;
        Ok(())
    }

    #[tokio::test]
    async fn backfill_only_queues_missing_body_vectors_and_keeps_paper_ready() -> TestResult {
        let embedder = GatedEmbedder::default();
        let started = embedder.started.clone();
        let release = embedder.release.clone();
        let (mut lib, runner) = Library::with_embedder(Fake::Pdf, 1, embedder)?;
        let papers = runner.papers.clone();
        let jobs = runner.jobs.clone();
        let passages = PassageRepo::new(lib.db.clone());
        let missing = lib.paper().await?;
        let complete = lib.paper().await?;
        let empty = lib.paper().await?;
        let processing = lib.paper().await?;
        for paper in [missing, complete, empty] {
            papers.set_status(paper, PaperStatus::Ready, None).await?;
        }
        let mut embedded = Vec::new();
        for (paper, chunks) in [
            (
                missing,
                vec![passage(0, false), passage(1, false), passage(2, true)],
            ),
            (complete, vec![passage(0, false), passage(1, true)]),
        ] {
            let ids = passages.replace_for_paper(paper, chunks).await?;
            let body = ids.first().copied().ok_or("missing fixture passage")?;
            embedded.push((body, vec![1.0; EMBEDDING_DIMS]));
        }
        passages.set_embeddings(&embedded).await?;
        passages
            .replace_for_paper(processing, vec![passage(0, false)])
            .await?;
        let before = papers.get(missing).await?;
        let topics = store::topics::TopicRepo::new(lib.db.clone());
        let topic = topics
            .create(domain::values::TopicName::new("Backfill")?, None)
            .await?;
        topics.add_paper(topic, missing).await?;
        topics.add_paper(topic, complete).await?;

        assert_eq!(runner.backfill_embeddings().await?, 1);
        assert_eq!(runner.backfill_embeddings().await?, 0);
        let queued = jobs.for_paper(missing).await?;
        assert!(
            matches!(queued.as_slice(), [job] if job.stage == Embed && job.status == JobStatus::Queued)
        );
        for paper in [complete, empty, processing] {
            assert!(jobs.for_paper(paper).await?.is_empty());
        }

        let (stop, worker) = start(runner);
        timeout(WAIT, started.notified()).await?;
        assert_eq!(papers.get(missing).await?, before);
        assert!(
            matches!(jobs.for_paper(missing).await?.as_slice(), [job] if job.status == JobStatus::Running)
        );
        assert_eq!(jobs.enqueue_embedding_backfill().await?, 0);
        release.notify_one();
        assert!(stop.send(()).is_ok());
        timeout(WAIT, worker).await??;

        assert_eq!(papers.get(missing).await?, before);
        assert!(
            matches!(jobs.for_paper(missing).await?.as_slice(), [job] if job.stage == Embed && job.status == JobStatus::Done)
        );
        let stored = passages.for_paper(missing).await?;
        let [original, filled, reference] = stored.as_slice() else {
            return Err("expected three fixture passages".into());
        };
        assert_eq!(
            original.embedding.as_deref(),
            Some(&[1.0; EMBEDDING_DIMS][..])
        );
        assert_eq!(
            filled.embedding.as_ref().map(Vec::len),
            Some(EMBEDDING_DIMS)
        );
        assert!(reference.is_reference && reference.embedding.is_none());
        let graph = store::connections::ConnectionRepo::new(lib.db.clone())
            .view(topic)
            .await?;
        assert!(
            matches!(graph.edges.as_slice(),[link] if link.kind==domain::enums::ConnectionKind::Similar)
        );
        assert_eq!(jobs.enqueue_embedding_backfill().await?, 0);
        assert!(matches!(
            lib.events.try_recv(),
            Err(broadcast::error::TryRecvError::Closed)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn interrupted_backfill_is_requeued_and_failures_keep_paper_ready() -> TestResult {
        let (lib, runner) =
            Library::with_embedder(Fake::Pdf, 1, FailingEmbedder(ModelError::Unauthorized))?;
        let paper = lib.paper().await?;
        runner
            .papers
            .set_status(paper, PaperStatus::Ready, None)
            .await?;
        PassageRepo::new(lib.db)
            .replace_for_paper(paper, vec![passage(0, false)])
            .await?;
        assert_eq!(runner.backfill_embeddings().await?, 1);
        let interrupted = runner
            .jobs
            .claim_next()
            .await?
            .ok_or("missing initial backfill job")?;
        runner.recover().await?;
        assert_eq!(runner.papers.get(paper).await?.status, PaperStatus::Ready);
        assert_eq!(runner.backfill_embeddings().await?, 1);
        let job = runner
            .jobs
            .claim_next()
            .await?
            .ok_or("missing backfill job")?;
        let outcome = runner.pipeline.run(job.paper_id, job.stage).await;
        runner.persist(&job, outcome).await?;

        assert_eq!(runner.papers.get(paper).await?.status, PaperStatus::Ready);
        assert!(matches!(
            runner.jobs.for_paper(paper).await?.as_slice(),
            [previous, job] if previous.id == interrupted.id
                && previous.status == JobStatus::Failed && job.status == JobStatus::Failed
                && job.last_error.as_deref() == Some("The embedding service isn't available. Check the model provider key and retry.")
        ));
        assert_eq!(runner.backfill_embeddings().await?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn bounds_parallel_extraction_and_reports_plain_failures() -> TestResult {
        let counts = Arc::new(Counts::default());
        let (mut lib, runner) = Library::setup(Fake::Slow(counts.clone()), 2)?;
        for _ in 0..4 {
            lib.upload().await?;
        }
        let (_stop, _worker) = start(runner);
        for _ in 0..4 {
            let event = lib.event().await?;
            let paper = PaperRepo::new(lib.db.clone()).get(event.paper_id).await?;
            assert_eq!(event.status, PaperStatus::Failed);
            assert_eq!(paper.status, event.status);
            assert_eq!(
                event.failure_reason.as_deref(),
                Some("Processing this PDF took too long and was stopped.")
            );
            assert_eq!(paper.failure_reason, event.failure_reason);
            let jobs = JobRepo::new(lib.db.clone())
                .for_paper(event.paper_id)
                .await?;
            assert!(
                matches!(jobs.as_slice(), [job] if job.status == JobStatus::Failed && job.last_error == event.failure_reason)
            );
        }
        assert_eq!(counts.peak.load(SeqCst), 2);
        Ok(())
    }

    #[tokio::test]
    async fn recovery_preserves_queued_work_and_fails_stranded_papers() -> TestResult {
        let (lib, runner) = Library::setup(Fake::Pdf, 1)?;
        let running = lib.upload().await?;
        let stranded = lib.paper().await?;
        let queued = lib.upload().await?;
        runner.jobs.claim_next().await?;
        runner.recover().await?;
        assert!(
            matches!(runner.jobs.for_paper(running).await?.as_slice(),[job] if job.status == JobStatus::Failed)
        );
        for id in [running, stranded] {
            let paper = runner.papers.get(id).await?;
            assert_eq!(paper.status, PaperStatus::Failed);
            assert_eq!(paper.failure_reason.as_deref(), Some(INTERRUPTED));
        }
        assert_eq!(
            runner.papers.get(queued).await?.status,
            PaperStatus::Processing
        );
        Ok(())
    }

    #[tokio::test]
    async fn missing_cache_stops_after_three_extractions() -> TestResult {
        let (mut lib, runner) = Library::setup(Fake::Pdf, 1)?;
        let id = lib.paper().await?;
        for _ in 0..3 {
            let job = runner.jobs.enqueue(id, Extract).await?;
            runner.jobs.claim_next().await?;
            runner.jobs.finish(job).await?;
        }
        runner.jobs.enqueue(id, Chunk).await?;
        let (_stop, _worker) = start(runner);
        let event = lib.event().await?;
        assert_eq!(event.status, PaperStatus::Failed);
        assert_eq!(event.failure_reason.as_deref(), Some(EXHAUSTED));
        assert_eq!(JobRepo::new(lib.db).for_paper(id).await?.len(), 4);
        Ok(())
    }

    #[tokio::test]
    async fn shutdown_bounds_drain_time_and_leaves_queued_work() -> TestResult {
        let started = Arc::new(Notify::new());
        let (lib, runner) = Library::setup(Fake::Hung(started.clone()), 1)?;
        let first = lib.upload().await?;
        let second = lib.upload().await?;
        let (stop, worker) = start(runner);
        timeout(WAIT, started.notified()).await?;
        tokio::time::pause();
        assert!(stop.send(()).is_ok());
        let before = tokio::time::Instant::now();
        timeout(Duration::from_secs(11), worker).await??;
        assert!(before.elapsed() >= Duration::from_secs(10));
        let jobs = JobRepo::new(lib.db);
        for (id, status) in [(first, JobStatus::Running), (second, JobStatus::Queued)] {
            assert!(matches!(jobs.for_paper(id).await?.as_slice(), [job] if job.status == status));
        }
        Ok(())
    }

    #[tokio::test]
    async fn panic_fails_only_its_job() -> TestResult {
        let (mut lib, runner) = Library::setup(Fake::Panic, 0)?;
        let first = lib.upload().await?;
        let second = lib.paper().await?;
        runner.jobs.enqueue(second, Connect).await?;
        let (_stop, _worker) = start(runner);
        let failure = lib.event().await?;
        assert_eq!(
            (failure.paper_id, failure.status),
            (first, PaperStatus::Failed)
        );
        assert_eq!(
            failure.failure_reason,
            Some(StageError::Processing.user_message())
        );
        let ready = lib.event().await?;
        assert_eq!((ready.paper_id, ready.status), (second, PaperStatus::Ready));
        Ok(())
    }
}
