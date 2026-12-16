//! Persists the ingestion queue and its job state transitions.

use domain::{
    enums::{JobStage, JobStatus, PaperStatus, ParseEnumError},
    ids::{JobId, PaperId},
};
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params, types::FromSql};
use time::OffsetDateTime;

use crate::{
    db::{Db, StoreError},
    timestamp,
};

const MAX_ERROR_CHARS: usize = 1_000;
const INTERRUPTED_REASON: &str = "Processing was interrupted (the app stopped). Retry to continue.";

/// A persisted ingestion stage for a paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// The job's database ID.
    pub id: JobId,
    /// The paper being processed.
    pub paper_id: PaperId,
    /// The pipeline stage this job executes.
    pub stage: JobStage,
    /// The job's current queue status.
    pub status: JobStatus,
    /// The number of times the job has been claimed, including retries.
    pub attempts: u64,
    /// The most recent failure reason, cleared when the job is retried.
    pub last_error: Option<String>,
    /// When the job was inserted or last changed status.
    pub updated_at: OffsetDateTime,
}

/// Reads and writes ingestion jobs through a shared database handle.
#[derive(Debug, Clone)]
pub struct JobRepo {
    db: Db,
}

impl JobRepo {
    /// Creates a job repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Queues a stage with zero attempts, or returns the oldest queued or running
    /// job for the same paper and stage if one already exists.
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails, including if the paper
    /// does not exist, or if the timestamp cannot be stored.
    pub async fn enqueue(&self, paper: PaperId, stage: JobStage) -> Result<JobId, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let existing = transaction
                    .query_row(
                        "SELECT id FROM job
                         WHERE paper_id = ?1 AND stage = ?2 AND status IN (?3, ?4)
                         ORDER BY id LIMIT 1",
                        params![
                            paper.get(),
                            stage.as_str(),
                            JobStatus::Queued.as_str(),
                            JobStatus::Running.as_str(),
                        ],
                        |row| row.get(0),
                    )
                    .optional()?;
                let id = match existing {
                    Some(id) => id,
                    None => transaction
                        .prepare(
                            "INSERT INTO job (paper_id, stage, status, updated_at)
                             VALUES (?1, ?2, ?3, ?4)",
                        )?
                        .insert(params![
                            paper.get(),
                            stage.as_str(),
                            JobStatus::Queued.as_str(),
                            timestamp::encode(OffsetDateTime::now_utc())?,
                        ])?,
                };
                transaction.commit()?;
                Ok(JobId::new(id))
            })
            .await
    }

    /// Moves an idle ready paper back to processing and queues extraction atomically.
    /// Returns `false` when the paper is missing, is not ready, or already has active work.
    ///
    /// # Errors
    /// Returns an error if the status change or queue insertion fails.
    pub async fn reprocess_ready(&self, paper: PaperId) -> Result<bool, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                let changed = transaction.execute(
                    "UPDATE paper SET status = ?1, failure_reason = NULL, updated_at = ?2
                     WHERE id = ?3 AND status = ?4 AND NOT EXISTS (
                         SELECT 1 FROM job WHERE paper_id = ?3 AND status IN (?5, ?6)
                     )",
                    params![
                        PaperStatus::Processing.as_str(),
                        now,
                        paper.get(),
                        PaperStatus::Ready.as_str(),
                        JobStatus::Queued.as_str(),
                        JobStatus::Running.as_str(),
                    ],
                )?;
                if changed == 0 {
                    return Ok(false);
                }
                transaction.execute(
                    "INSERT INTO job (paper_id, stage, status, updated_at) VALUES (?1, ?2, ?3, ?4)",
                    params![
                        paper.get(),
                        JobStage::Extract.as_str(),
                        JobStatus::Queued.as_str(),
                        now
                    ],
                )?;
                transaction.commit()?;
                Ok(true)
            })
            .await
    }

    /// Queues embedding jobs for ready papers with missing body embeddings.
    /// Returns the number of new jobs, excluding papers with a queued or running embed job.
    ///
    /// # Errors
    /// Returns an error if the insert or timestamp encoding fails.
    pub async fn enqueue_embedding_backfill(&self) -> Result<usize, StoreError> {
        self.enqueue_model_backfill(None).await
    }

    /// Queues missing vectors in the selected model namespace.
    ///
    /// # Errors
    /// Returns an error if queued work cannot be persisted.
    pub async fn enqueue_model_backfill(
        &self,
        local_model: Option<&str>,
    ) -> Result<usize, StoreError> {
        let model = local_model.map(str::to_owned);
        self.db
            .call(move |db| {
                Ok(db.execute(
                    "INSERT INTO job (paper_id, stage, status, updated_at)
                     SELECT paper.id, ?1, ?2, ?3 FROM paper
                     WHERE paper.status = ?4
                       AND EXISTS (
                           SELECT 1 FROM passage
                           WHERE passage.paper_id = paper.id
                             AND passage.in_references = 0
                             AND passage.section IS NOT ?7
                             AND CASE WHEN ?6 IS NULL THEN passage.embedding IS NULL ELSE NOT EXISTS (
                                 SELECT 1 FROM passage_local_vector WHERE passage_id = passage.id AND model = ?6
                             ) END
                       )
                       AND NOT EXISTS (
                           SELECT 1 FROM job WHERE job.paper_id = paper.id
                             AND job.stage = ?1 AND job.status IN (?2, ?5)
                       )
                     ORDER BY paper.id",
                    params![
                        JobStage::Embed.as_str(),
                        JobStatus::Queued.as_str(),
                        timestamp::encode(OffsetDateTime::now_utc())?,
                        PaperStatus::Ready.as_str(),
                        JobStatus::Running.as_str(),
                        model,
                        domain::dto::IMAGE_REGION_SECTION,
                    ],
                )?)
            })
            .await
    }

    /// Atomically claims the queued job with the lowest ID and increments its attempts.
    /// Returns the updated job, or `None` if the queue is empty.
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails, the timestamp cannot be
    /// stored, or the claimed job contains invalid data.
    pub async fn claim_next(&self) -> Result<Option<Job>, StoreError> {
        self.db
            .call(|db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let job = {
                    let mut statement = transaction.prepare(
                        "UPDATE job SET status = ?1, attempts = attempts + 1, updated_at = ?2
                         WHERE id = (SELECT id FROM job WHERE status = ?3 ORDER BY id LIMIT 1)
                         RETURNING id, paper_id, stage, status, attempts, last_error, updated_at",
                    )?;
                    let mut rows = statement.query(params![
                        JobStatus::Running.as_str(),
                        timestamp::encode(OffsetDateTime::now_utc())?,
                        JobStatus::Queued.as_str(),
                    ])?;
                    rows.next()?.map(decode_job).transpose()?
                };
                transaction.commit()?;
                Ok(job)
            })
            .await
    }

    /// Marks a running job as done and clears its last error.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the ID does not identify a running job,
    /// or another error if the update or timestamp encoding fails.
    pub async fn finish(&self, id: JobId) -> Result<(), StoreError> {
        self.complete(id, JobStatus::Done, None).await
    }

    /// Queue the running job again after its worker saved partial progress.
    ///
    /// # Errors
    /// Returns a store error if the running job cannot be updated.
    pub async fn yield_after_progress(&self, id: JobId) -> Result<(), StoreError> {
        self.complete(id, JobStatus::Queued, None).await
    }

    /// List interrupted extraction jobs so ingestion can check their OCR checkpoints.
    ///
    /// # Errors
    /// Returns a store error if the rows cannot be read.
    pub async fn running_extractions(&self) -> Result<Vec<Job>, StoreError> {
        self.db
            .call(|db| {
                let mut statement = db.prepare(
                    "SELECT id, paper_id, stage, status, attempts, last_error, updated_at
                 FROM job WHERE stage = 'extract' AND status = 'running' ORDER BY id",
                )?;
                let mut rows = statement.query([])?;
                let mut jobs = Vec::new();
                while let Some(row) = rows.next()? {
                    jobs.push(decode_job(row)?);
                }
                Ok(jobs)
            })
            .await
    }

    /// Marks a running job as failed and stores up to 1,000 Unicode characters of its reason.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if the ID does not identify a running job,
    /// or another error if the update or timestamp encoding fails.
    pub async fn fail(&self, id: JobId, reason: &str) -> Result<(), StoreError> {
        let reason = reason.chars().take(MAX_ERROR_CHARS).collect();
        self.complete(id, JobStatus::Failed, Some(reason)).await
    }

    async fn complete(
        &self,
        id: JobId,
        status: JobStatus,
        last_error: Option<String>,
    ) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let changed = db.execute(
                    "UPDATE job SET status = ?1, last_error = ?2, updated_at = ?3
                     WHERE id = ?4 AND status = ?5",
                    params![
                        status.as_str(),
                        last_error,
                        timestamp::encode(OffsetDateTime::now_utc())?,
                        id.get(),
                        JobStatus::Running.as_str(),
                    ],
                )?;
                if changed == 0 {
                    return Err(StoreError::NotFound {
                        entity: "running job",
                    });
                }
                Ok(())
            })
            .await
    }

    /// Fails every running job on startup with an interruption reason and returns
    /// the number changed. The runner handles the corresponding paper status updates.
    ///
    /// # Errors
    ///
    /// Returns an error if the update or timestamp encoding fails.
    pub async fn mark_interrupted(&self) -> Result<usize, StoreError> {
        self.db
            .call(|db| {
                Ok(db.execute(
                    "UPDATE job SET status = ?1, last_error = ?2, updated_at = ?3
                     WHERE status = ?4",
                    params![
                        JobStatus::Failed.as_str(),
                        INTERRUPTED_REASON,
                        timestamp::encode(OffsetDateTime::now_utc())?,
                        JobStatus::Running.as_str(),
                    ],
                )?)
            })
            .await
    }

    /// Requeues all failed jobs for a paper, clears their errors, and returns the
    /// number changed. The jobs keep their attempt counts and IDs.
    ///
    /// # Errors
    ///
    /// Returns an error if the update or timestamp encoding fails.
    pub async fn retry_failed(&self, paper: PaperId) -> Result<usize, StoreError> {
        self.db
            .call(move |db| {
                Ok(db.execute(
                    "UPDATE job SET status = ?1, last_error = NULL, updated_at = ?2
                     WHERE paper_id = ?3 AND status = ?4",
                    params![
                        JobStatus::Queued.as_str(),
                        timestamp::encode(OffsetDateTime::now_utc())?,
                        paper.get(),
                        JobStatus::Failed.as_str(),
                    ],
                )?)
            })
            .await
    }

    /// Lists the jobs for a paper, ordered by ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails or a stored job cannot be decoded.
    pub async fn for_paper(&self, paper: PaperId) -> Result<Vec<Job>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT id, paper_id, stage, status, attempts, last_error, updated_at
                     FROM job WHERE paper_id = ?1 ORDER BY id",
                )?;
                statement
                    .query_and_then([paper.get()], decode_job)?
                    .collect()
            })
            .await
    }

    /// Returns the number of queued and running jobs across all papers.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails or the count cannot fit in a `usize`.
    pub async fn active_count(&self) -> Result<usize, StoreError> {
        self.db
            .call(|db| {
                let count: i64 = db.query_row(
                    "SELECT count(*) FROM job WHERE status IN (?1, ?2)",
                    [JobStatus::Queued.as_str(), JobStatus::Running.as_str()],
                    |row| row.get(0),
                )?;
                usize::try_from(count).map_err(|_| StoreError::Corrupt {
                    what: format!("active job count {count} cannot fit in a usize"),
                })
            })
            .await
    }
}

fn decode_job(row: &Row<'_>) -> Result<Job, StoreError> {
    let invalid_enum = |error: ParseEnumError| StoreError::Corrupt {
        what: error.to_string(),
    };
    let attempts: i64 = job_column(row, "attempts")?;
    Ok(Job {
        id: JobId::new(job_column(row, "id")?),
        paper_id: PaperId::new(job_column(row, "paper_id")?),
        stage: job_column::<String>(row, "stage")?
            .parse()
            .map_err(invalid_enum)?,
        status: job_column::<String>(row, "status")?
            .parse()
            .map_err(invalid_enum)?,
        attempts: u64::try_from(attempts).map_err(|_| StoreError::Corrupt {
            what: format!("negative job attempt count {attempts}"),
        })?,
        last_error: job_column(row, "last_error")?,
        updated_at: timestamp::decode(&job_column::<String>(row, "updated_at")?)?,
    })
}

fn job_column<T: FromSql>(row: &Row<'_>, column: &str) -> Result<T, StoreError> {
    row.get(column).map_err(|error| StoreError::Corrupt {
        what: format!("job.{column}: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::sync::Barrier;

    use super::*;

    const PAPER: PaperId = PaperId::new(1);
    const OTHER_PAPER: PaperId = PaperId::new(2);

    async fn setup() -> Result<(Db, JobRepo), StoreError> {
        let db = Db::open_in_memory()?;
        db.call(|db| {
            db.execute(
                "INSERT INTO paper (id, title, status, metadata_source, created_at, updated_at)
                 VALUES (?1, 'First paper', 'processing', 'pdf', ?3, ?3),
                        (?2, 'Second paper', 'processing', 'pdf', ?3, ?3)",
                params![
                    PAPER.get(),
                    OTHER_PAPER.get(),
                    timestamp::encode(OffsetDateTime::UNIX_EPOCH)?,
                ],
            )?;
            Ok(())
        })
        .await?;
        let repo = JobRepo::new(db.clone());
        Ok((db, repo))
    }

    fn job_state(job: &Job) -> (JobId, JobStatus, u64, Option<&str>) {
        (job.id, job.status, job.attempts, job.last_error.as_deref())
    }

    #[tokio::test]
    async fn enqueue_reuses_only_active_jobs_for_the_same_paper_and_stage() -> Result<(), StoreError>
    {
        let (_, repo) = setup().await?;
        let extract = repo.enqueue(PAPER, JobStage::Extract).await?;
        assert_eq!(repo.enqueue(PAPER, JobStage::Extract).await?, extract);

        let metadata = repo.enqueue(PAPER, JobStage::Metadata).await?;
        let other = repo.enqueue(OTHER_PAPER, JobStage::Extract).await?;
        assert_ne!(metadata, extract);
        assert_ne!(other, extract);
        assert_eq!(repo.active_count().await?, 3);
        assert_eq!(
            repo.for_paper(PAPER)
                .await?
                .iter()
                .map(job_state)
                .collect::<Vec<_>>(),
            [
                (extract, JobStatus::Queued, 0, None),
                (metadata, JobStatus::Queued, 0, None)
            ],
        );

        assert_eq!(repo.claim_next().await?.map(|job| job.id), Some(extract));
        assert_eq!(repo.enqueue(PAPER, JobStage::Extract).await?, extract);
        repo.finish(extract).await?;

        let fresh = repo.enqueue(PAPER, JobStage::Extract).await?;
        assert_ne!(fresh, extract);
        assert_eq!(repo.active_count().await?, 3);
        Ok(())
    }

    #[tokio::test]
    async fn reprocess_queues_extraction_only_after_embedding_finishes() -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        let papers = crate::papers::PaperRepo::new(db);
        papers.set_status(PAPER, PaperStatus::Ready, None).await?;
        let embed = repo.enqueue(PAPER, JobStage::Embed).await?;

        assert!(!repo.reprocess_ready(PAPER).await?);
        assert_eq!(papers.get(PAPER).await?.status, PaperStatus::Ready);
        assert_eq!(repo.claim_next().await?.map(|job| job.id), Some(embed));
        assert!(!repo.reprocess_ready(PAPER).await?);
        repo.finish(embed).await?;

        let (first, second) =
            tokio::join!(repo.reprocess_ready(PAPER), repo.reprocess_ready(PAPER));
        assert_ne!(first?, second?);
        assert_eq!(papers.get(PAPER).await?.status, PaperStatus::Processing);
        assert_eq!(repo.active_count().await?, 1);
        assert_eq!(
            repo.claim_next().await?.map(|job| job.stage),
            Some(JobStage::Extract)
        );
        Ok(())
    }

    #[tokio::test]
    async fn yielding_progress_reclaims_the_same_extraction_job() -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        let id = repo.enqueue(PAPER, JobStage::Extract).await?;
        assert_eq!(repo.claim_next().await?.map(|job| job.id), Some(id));
        repo.yield_after_progress(id).await?;
        let next = repo.claim_next().await?;
        assert_eq!(next.map(|job| (job.id, job.attempts)), Some((id, 2)));
        assert_eq!(repo.for_paper(PAPER).await?.len(), 1);
        Ok(())
    }

    #[tokio::test]
    async fn claim_takes_the_lowest_queued_id_and_updates_attempts_and_timestamp()
    -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        assert_eq!(repo.claim_next().await?, None);
        let older = repo.enqueue(OTHER_PAPER, JobStage::Metadata).await?;
        let newer = repo.enqueue(PAPER, JobStage::Extract).await?;
        db.call(move |db| {
            db.execute(
                "UPDATE job SET updated_at = ?1 WHERE id = ?2",
                params![timestamp::encode(OffsetDateTime::UNIX_EPOCH)?, older.get()],
            )?;
            Ok(())
        })
        .await?;

        let job = repo.claim_next().await?.expect("oldest queued job");
        assert_eq!(job.id, older);
        assert_eq!(job.paper_id, OTHER_PAPER);
        assert_eq!(job.stage, JobStage::Metadata);
        assert_eq!(job.status, JobStatus::Running);
        assert_eq!(job.attempts, 1);
        assert!(job.updated_at > OffsetDateTime::UNIX_EPOCH);
        assert_eq!(repo.for_paper(OTHER_PAPER).await?, [job]);
        assert_eq!(repo.claim_next().await?.map(|job| job.id), Some(newer));
        assert_eq!(repo.claim_next().await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_claimers_sharing_a_db_get_a_job_at_most_once() -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        let id = repo.enqueue(PAPER, JobStage::Extract).await?;
        let start = Arc::new(Barrier::new(2));
        let spawn_claimer = |repo: JobRepo, start: Arc<Barrier>| {
            tokio::spawn(async move {
                start.wait().await;
                repo.claim_next().await
            })
        };
        let first = spawn_claimer(repo.clone(), Arc::clone(&start));
        let second = spawn_claimer(repo.clone(), start);

        let claimed: Vec<_> = [first.await??, second.await??]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(claimed.iter().map(|job| job.id).collect::<Vec<_>>(), [id]);
        assert_eq!(repo.for_paper(PAPER).await?, claimed);
        assert_eq!(claimed.first().map(|job| job.attempts), Some(1));
        Ok(())
    }

    #[tokio::test]
    async fn completion_requires_running_status_and_failure_truncates_unicode()
    -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        let done = repo.enqueue(PAPER, JobStage::Extract).await?;
        let failed = repo.enqueue(PAPER, JobStage::Metadata).await?;
        assert!(matches!(
            repo.finish(done).await,
            Err(StoreError::NotFound { .. })
        ));
        assert!(matches!(
            repo.fail(failed, "too early").await,
            Err(StoreError::NotFound { .. })
        ));
        assert!(matches!(
            repo.finish(JobId::new(999)).await,
            Err(StoreError::NotFound { .. })
        ));

        repo.claim_next().await?;
        repo.finish(done).await?;
        repo.claim_next().await?;
        let truncated = "é".repeat(1_000);
        repo.fail(failed, &format!("{truncated}💡")).await?;

        assert!(matches!(
            repo.fail(done, "too late").await,
            Err(StoreError::NotFound { .. })
        ));
        assert!(matches!(
            repo.finish(failed).await,
            Err(StoreError::NotFound { .. })
        ));
        assert_eq!(
            repo.for_paper(PAPER)
                .await?
                .iter()
                .map(job_state)
                .collect::<Vec<_>>(),
            [
                (done, JobStatus::Done, 1, None),
                (failed, JobStatus::Failed, 1, Some(truncated.as_str()))
            ],
        );
        assert_eq!(repo.active_count().await?, 0);
        Ok(())
    }

    #[tokio::test]
    async fn mark_interrupted_fails_only_running_jobs_and_keeps_attempts() -> Result<(), StoreError>
    {
        let (_, repo) = setup().await?;
        let interrupted = repo.enqueue(PAPER, JobStage::Extract).await?;
        let queued = repo.enqueue(PAPER, JobStage::Metadata).await?;
        repo.claim_next().await?;

        assert_eq!(repo.mark_interrupted().await?, 1);
        assert_eq!(repo.mark_interrupted().await?, 0);
        assert_eq!(
            repo.for_paper(PAPER)
                .await?
                .iter()
                .map(job_state)
                .collect::<Vec<_>>(),
            [
                (
                    interrupted,
                    JobStatus::Failed,
                    1,
                    Some("Processing was interrupted (the app stopped). Retry to continue.")
                ),
                (queued, JobStatus::Queued, 0, None),
            ],
        );
        assert_eq!(repo.active_count().await?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn retry_requeues_only_the_selected_papers_failed_jobs_and_preserves_attempts()
    -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        let extract = repo.enqueue(PAPER, JobStage::Extract).await?;
        let metadata = repo.enqueue(PAPER, JobStage::Metadata).await?;
        let done = repo.enqueue(PAPER, JobStage::Chunk).await?;
        let other = repo.enqueue(OTHER_PAPER, JobStage::Extract).await?;
        repo.claim_next().await?;
        repo.fail(extract, "Could not read the PDF.").await?;
        repo.claim_next().await?;
        repo.fail(metadata, "Could not resolve metadata.").await?;
        repo.claim_next().await?;
        repo.finish(done).await?;
        repo.claim_next().await?;
        repo.fail(other, "Could not read the PDF.").await?;

        assert_eq!(repo.retry_failed(PAPER).await?, 2);
        assert_eq!(repo.retry_failed(PAPER).await?, 0);
        assert_eq!(
            repo.for_paper(PAPER)
                .await?
                .iter()
                .map(job_state)
                .collect::<Vec<_>>(),
            [
                (extract, JobStatus::Queued, 1, None),
                (metadata, JobStatus::Queued, 1, None),
                (done, JobStatus::Done, 1, None),
            ],
        );
        assert_eq!(
            repo.for_paper(OTHER_PAPER)
                .await?
                .first()
                .map(|job| job.status),
            Some(JobStatus::Failed)
        );
        let claimed = repo.claim_next().await?.expect("retried job");
        assert_eq!((claimed.id, claimed.attempts), (extract, 2));
        assert_eq!(repo.active_count().await?, 2);
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_paper_cascades_to_its_jobs() -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        repo.enqueue(PAPER, JobStage::Extract).await?;
        repo.enqueue(PAPER, JobStage::Metadata).await?;
        let remaining = repo.enqueue(OTHER_PAPER, JobStage::Extract).await?;
        db.call(|db| {
            db.execute("DELETE FROM paper WHERE id = ?1", [PAPER.get()])?;
            Ok(())
        })
        .await?;

        assert!(repo.for_paper(PAPER).await?.is_empty());
        assert_eq!(repo.active_count().await?, 1);
        assert_eq!(repo.claim_next().await?.map(|job| job.id), Some(remaining));
        Ok(())
    }

    #[tokio::test]
    async fn invalid_stored_stage_reports_corruption_and_rolls_back_the_claim()
    -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        let id = repo.enqueue(PAPER, JobStage::Extract).await?;
        db.call(move |db| {
            db.pragma_update(None, "ignore_check_constraints", true)?;
            db.execute("UPDATE job SET stage = 'unknown' WHERE id = ?1", [id.get()])?;
            db.pragma_update(None, "ignore_check_constraints", false)?;
            Ok(())
        })
        .await?;

        assert!(matches!(
            repo.for_paper(PAPER).await,
            Err(StoreError::Corrupt { .. })
        ));
        assert!(matches!(
            repo.claim_next().await,
            Err(StoreError::Corrupt { .. })
        ));
        db.call(move |db| {
            db.execute(
                "UPDATE job SET stage = ?1 WHERE id = ?2",
                params![JobStage::Extract.as_str(), id.get()],
            )?;
            Ok(())
        })
        .await?;
        let job = repo
            .claim_next()
            .await?
            .expect("job was rolled back to queued");
        assert_eq!((job.id, job.attempts), (id, 1));
        Ok(())
    }
}
