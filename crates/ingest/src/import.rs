//! Import scholarly metadata and, when available, an open-access PDF.

use std::{path::PathBuf, sync::Arc};

use domain::{
    enums::{JobStage, MetadataSource, PaperStatus},
    ids::{PaperId, TopicId},
    values::{Identifier, PublicationYear, parse_identifier},
};
use scholar::{ScholarError, ScholarlySource, WorkMetadata, download::PdfDownloader};
use store::{
    authors::AuthorRepo,
    db::{Db, StoreError},
    files::FileStore,
    jobs::JobRepo,
    papers::{MetadataUpdate, NewPaper, PaperRepo},
    topics::TopicRepo,
};
use thiserror::Error;
use time::OffsetDateTime;

/// Result of adding a paper to the library and optionally a topic.
#[derive(Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    /// The PDF is stored and extraction is queued.
    Queued {
        /// Newly created paper.
        paper: PaperId,
    },
    /// The paper can receive a PDF later.
    MetadataOnly {
        /// Newly created paper.
        paper: PaperId,
        /// Safe explanation if a PDF was offered but could not be saved.
        reason: Option<String>,
    },
    /// An identifier or the downloaded bytes matched a library paper.
    Duplicate {
        /// Paper reused for the requested topic.
        existing: PaperId,
    },
}

/// Failures that prevent completing an identifier import.
#[derive(Debug, Error)]
pub enum ImportError {
    /// The input could not be parsed.
    #[error("That doesn't look like a DOI or arXiv ID.")]
    InvalidIdentifier,
    /// No provider recognized the work.
    #[error("No paper was found for that identifier.")]
    NotFound,
    /// A provider failed and no fallback succeeded.
    #[error("The paper database couldn't be reached. Try again later.")]
    Unavailable,
    /// A local repository operation failed.
    #[error("The paper library could not be updated.")]
    Store(#[from] StoreError),
    /// A redundant PDF could not be removed.
    #[error("Could not remove the duplicate PDF.")]
    Cleanup(#[from] store::files::FileStoreError),
}

/// Imports identifiers using ordered scholarly sources and a shared library.
pub struct Importer {
    sources: Vec<Arc<dyn ScholarlySource>>,
    downloader: Arc<PdfDownloader>,
    papers: PaperRepo,
    files: FileStore,
    jobs: JobRepo,
    authors: AuthorRepo,
    topics: TopicRepo,
    temp_dir: PathBuf,
}

impl Importer {
    /// Use the library's configured file store and an existing staging directory.
    #[must_use]
    pub fn new(
        sources: Vec<Arc<dyn ScholarlySource>>,
        downloader: Arc<PdfDownloader>,
        db: Db,
        files: FileStore,
        temp_dir: PathBuf,
    ) -> Self {
        Self {
            sources,
            downloader,
            files,
            temp_dir,
            papers: PaperRepo::new(db.clone()),
            jobs: JobRepo::new(db.clone()),
            authors: AuthorRepo::new(db.clone()),
            topics: TopicRepo::new(db),
        }
    }

    /// Resolve a DOI or arXiv ID and add the resulting paper to the requested topic.
    /// FR-006 treats identical PDFs as duplicates even across distinct identifiers.
    /// Stage the download before insertion so a hash match leaves no extra row.
    ///
    /// # Errors
    /// Returns [`ImportError::InvalidIdentifier`] for bad input, [`ImportError::NotFound`]
    /// or [`ImportError::Unavailable`] for lookup failures, and [`ImportError::Store`]
    /// for local database failures. [`ImportError::Cleanup`] indicates failed file
    /// cleanup after a database error. Download failures preserve the metadata.
    pub async fn import(
        &self,
        input: &str,
        topic: Option<TopicId>,
    ) -> Result<ImportOutcome, ImportError> {
        let id = parse_identifier(input).map_err(|_| ImportError::InvalidIdentifier)?;
        let (doi, arxiv) = match &id {
            Identifier::Doi(doi) => (Some(doi), None),
            Identifier::Arxiv(arxiv) => (None, Some(arxiv)),
        };
        if let Some(existing) = self.papers.find_duplicate(doi, arxiv, None, None).await? {
            return self.reuse(existing, topic).await;
        }

        let mut work = self.lookup(&id).await?;
        match id {
            Identifier::Doi(doi) => work.doi = Some(doi),
            Identifier::Arxiv(arxiv) => work.arxiv_id = Some(arxiv),
        }
        if let Some(existing) = self.find_work(&work).await? {
            return self.reuse(existing, topic).await;
        }

        let (pdf, reason) = match &work.oa_pdf_url {
            Some(url) => match self.downloader.download_pdf(url, &self.temp_dir).await {
                Ok(pdf) => (Some(pdf), None),
                Err(error) => (None, Some(error.to_string())),
            },
            None => (None, None),
        };
        if let Some(pdf) = &pdf
            && let Some(existing) = self
                .papers
                .find_duplicate(None, None, None, Some(&pdf.sha256_hex))
                .await?
        {
            return self.reuse(existing, topic).await;
        }

        let mut new = NewPaper::new(
            std::mem::take(&mut work.title),
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        );
        new.abstract_text = work.abstract_text.take();
        new.year = work
            .year
            .and_then(|year| PublicationYear::new(year, OffsetDateTime::now_utc().year()).ok());
        new.doi = work.doi.clone();
        new.arxiv_id = work.arxiv_id.clone();
        new.openalex_id = work.openalex_id.clone();
        let paper = match self.papers.insert(new).await {
            Ok(paper) => paper,
            Err(error @ StoreError::Conflict { .. }) => {
                // Another import may have completed during the download.
                let existing = self.find_work(&work).await?.ok_or(error)?;
                return self.reuse(existing, topic).await;
            }
            Err(error) => return Err(error.into()),
        };
        if let Err(error) = self.add_details(paper, &work.authors, topic).await {
            self.papers.delete(paper).await?;
            return Err(error.into());
        }
        let Some(pdf) = pdf else {
            return Ok(ImportOutcome::MetadataOnly { paper, reason });
        };
        self.attach(paper, pdf, topic).await
    }

    async fn attach(
        &self,
        paper: PaperId,
        pdf: scholar::download::DownloadedPdf,
        topic: Option<TopicId>,
    ) -> Result<ImportOutcome, ImportError> {
        if self
            .files
            .store_file(
                paper,
                &pdf.file,
                &pdf.sha256_hex,
                "paper.pdf",
                pdf.size_bytes,
            )
            .await
            .is_err()
        {
            return Ok(ImportOutcome::MetadataOnly {
                paper,
                reason: Some("Could not save the downloaded PDF.".into()),
            });
        }

        // Record the digest only once storage succeeds, so a failed save never
        // prevents a later upload of the same bytes.
        let update = MetadataUpdate {
            content_hash: Some(pdf.sha256_hex.clone()),
            ..Default::default()
        };
        if let Err(error) = self
            .papers
            .apply_metadata(paper, update, MetadataSource::Identifier)
            .await
        {
            self.files.delete_for_paper(paper).await?;
            if matches!(error, StoreError::Conflict { .. })
                && let Some(existing) = self
                    .papers
                    .find_duplicate(None, None, None, Some(&pdf.sha256_hex))
                    .await?
            {
                self.papers.delete(paper).await?;
                return self.reuse(existing, topic).await;
            }
            return Err(error.into());
        }
        self.papers
            .set_status(paper, PaperStatus::Processing, None)
            .await?;
        if let Err(error) = self.jobs.enqueue(paper, JobStage::Extract).await {
            self.papers
                .set_status(
                    paper,
                    PaperStatus::Failed,
                    Some("Could not queue PDF extraction.".into()),
                )
                .await?;
            return Err(error.into());
        }
        Ok(ImportOutcome::Queued { paper })
    }

    async fn lookup(&self, id: &Identifier) -> Result<WorkMetadata, ImportError> {
        let mut unavailable = self.sources.is_empty();
        for source in &self.sources {
            match source.lookup(id).await {
                Ok(work) => return Ok(work),
                Err(ScholarError::NotFound) => {}
                Err(_) => unavailable = true,
            }
        }
        Err(if unavailable {
            ImportError::Unavailable
        } else {
            ImportError::NotFound
        })
    }

    async fn find_work(&self, work: &WorkMetadata) -> Result<Option<PaperId>, StoreError> {
        self.papers
            .find_duplicate(
                work.doi.as_ref(),
                work.arxiv_id.as_ref(),
                work.openalex_id.as_deref(),
                None,
            )
            .await
    }

    async fn add_details(
        &self,
        paper: PaperId,
        authors: &[String],
        topic: Option<TopicId>,
    ) -> Result<(), StoreError> {
        self.authors.set_paper_authors(paper, authors).await?;
        if let Some(topic) = topic {
            self.topics.add_paper(topic, paper).await?;
        }
        Ok(())
    }

    async fn reuse(
        &self,
        existing: PaperId,
        topic: Option<TopicId>,
    ) -> Result<ImportOutcome, ImportError> {
        if let Some(topic) = topic {
            self.topics.add_paper(topic, existing).await?;
        }
        Ok(ImportOutcome::Duplicate { existing })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        error::Error,
        sync::atomic::{AtomicUsize, Ordering},
    };

    use domain::{
        enums::JobStatus,
        values::{Doi, TopicName},
    };
    use futures::{future::BoxFuture, stream};
    use scholar::{
        SourceKind,
        download::{DownloadError, PdfResponse, PdfTransport},
        fixture::FixtureScholarlySource,
    };
    use tempfile::TempDir;

    use super::*;

    const DOI: &str = "10.18653/v1/n19-1423";
    const ARXIV: &str = "1706.03762";
    type TestResult = Result<(), Box<dyn Error>>;

    #[derive(Default)]
    struct Source {
        calls: AtomicUsize,
        error: Option<ScholarError>,
        revealed: Option<Doi>,
    }

    impl ScholarlySource for Source {
        fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            let result = FixtureScholarlySource.lookup(id);
            Box::pin(async move {
                if let Some(error) = &self.error {
                    return Err(error.clone());
                }
                let mut work = result.await?;
                if self.revealed.is_some() {
                    work.doi = self.revealed.clone();
                }
                Ok(work)
            })
        }

        fn kind(&self) -> SourceKind {
            SourceKind::Arxiv
        }
    }

    struct Transport {
        calls: Arc<AtomicUsize>,
        bytes: Vec<u8>,
    }

    impl PdfTransport for Transport {
        fn get(&self, _: url::Url) -> BoxFuture<'_, Result<PdfResponse, DownloadError>> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Box::pin(async move {
                Ok(PdfResponse {
                    status: 200,
                    location: None,
                    content_length: None,
                    body: Box::pin(stream::iter([Ok(self.bytes.clone().into())])),
                })
            })
        }
    }

    struct Library {
        importer: Importer,
        source: Arc<Source>,
        downloads: Arc<AtomicUsize>,
        _dir: TempDir,
    }

    fn pdf() -> std::io::Result<Vec<u8>> {
        std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pdf/generated/valid-3pages.pdf"
        ))
    }

    fn library(bytes: Vec<u8>) -> Result<Library, Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let db = Db::open_in_memory()?;
        let files = FileStore::new(db.clone(), dir.path().join("files"));
        let source = Arc::new(Source::default());
        let downloads = Arc::new(AtomicUsize::new(0));
        let transport = Transport {
            calls: downloads.clone(),
            bytes,
        };
        let importer = Importer::new(
            vec![source.clone()],
            Arc::new(PdfDownloader::with_transport(transport, 50_000_000)),
            db,
            files,
            dir.path().to_owned(),
        );
        Ok(Library {
            importer,
            source,
            downloads,
            _dir: dir,
        })
    }

    #[tokio::test]
    async fn arxiv_stores_pdf_and_queues_extraction_in_topic() -> TestResult {
        let lib = library(pdf()?)?;
        let i = &lib.importer;
        let topic = i.topics.create(TopicName::new("Attention")?, None).await?;
        let ImportOutcome::Queued { paper } = i
            .import("https://arxiv.org/abs/1706.03762v7", Some(topic))
            .await?
        else {
            return Err("expected queued paper".into());
        };
        let row = i.papers.get(paper).await?;
        assert_eq!(row.status, PaperStatus::Processing);
        assert_eq!(row.metadata_source, MetadataSource::Identifier);
        assert_eq!(row.title, "Attention Is All You Need");
        assert_eq!(row.arxiv_id.as_ref().map(|id| id.as_str()), Some(ARXIV));
        assert_eq!(row.year.map(PublicationYear::get), Some(2017));
        assert_eq!(i.authors.authors_of(paper).await?.len(), 8);
        assert_eq!(i.topics.papers_in(topic).await?, [paper]);
        let path = i.files.path_for(paper).await?.ok_or("missing file")?;
        assert_eq!(
            path.file_stem().and_then(|s| s.to_str()),
            row.content_hash.as_deref()
        );
        assert_eq!(std::fs::read(path)?, pdf()?);
        let jobs = i.jobs.for_paper(paper).await?;
        assert!(
            matches!(jobs.as_slice(), [job] if job.stage == JobStage::Extract && job.status == JobStatus::Queued)
        );
        Ok(())
    }

    #[tokio::test]
    async fn doi_without_pdf_is_metadata_only_and_reuse_skips_network() -> TestResult {
        let lib = library(vec![])?;
        let i = &lib.importer;
        let ImportOutcome::MetadataOnly {
            paper,
            reason: None,
        } = i.import(DOI, None).await?
        else {
            return Err("expected metadata only".into());
        };
        let row = i.papers.get(paper).await?;
        assert_eq!(row.status, PaperStatus::MetadataOnly);
        assert_eq!(row.doi.as_ref().map(Doi::as_str), Some(DOI));
        assert!(i.jobs.for_paper(paper).await?.is_empty());
        assert!(i.files.path_for(paper).await?.is_none());
        let topic = i.topics.create(TopicName::new("BERT")?, None).await?;
        for _ in 0..2 {
            assert_eq!(
                i.import("https://doi.org/10.18653/v1/N19-1423", Some(topic))
                    .await?,
                ImportOutcome::Duplicate { existing: paper }
            );
        }
        assert_eq!(i.topics.papers_in(topic).await?, [paper]);
        assert_eq!(lib.source.calls.load(Ordering::Relaxed), 1);
        assert_eq!(lib.downloads.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[tokio::test]
    async fn invalid_input_and_unknown_work_are_distinct() -> TestResult {
        let lib = library(vec![])?;
        assert!(matches!(
            lib.importer.import("bad input", None).await,
            Err(ImportError::InvalidIdentifier)
        ));
        assert_eq!(lib.source.calls.load(Ordering::Relaxed), 0);
        assert!(matches!(
            lib.importer
                .import("10.9999/paper-graph-does-not-exist", None)
                .await,
            Err(ImportError::NotFound)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn provider_failure_allows_fallback() -> TestResult {
        let mut lib = library(vec![])?;
        let i = &mut lib.importer;
        i.sources = vec![Arc::new(Source {
            error: Some(ScholarError::Unavailable {
                reason: "offline".into(),
            }),
            ..Default::default()
        })];
        assert!(matches!(
            i.import(DOI, None).await,
            Err(ImportError::Unavailable)
        ));
        i.sources.push(lib.source.clone());
        assert!(matches!(
            i.import(DOI, None).await?,
            ImportOutcome::MetadataOnly { .. }
        ));
        Ok(())
    }

    #[tokio::test]
    async fn doi_revealed_by_arxiv_reuses_paper_before_download() -> TestResult {
        let mut lib = library(vec![])?;
        let i = &mut lib.importer;
        let ImportOutcome::MetadataOnly { paper, .. } = i.import(DOI, None).await? else {
            return Err("expected metadata only".into());
        };
        i.sources = vec![Arc::new(Source {
            revealed: Some(Doi::parse(DOI)?),
            ..Default::default()
        })];
        assert_eq!(
            i.import("1810.04805", None).await?,
            ImportOutcome::Duplicate { existing: paper }
        );
        assert_eq!(lib.downloads.load(Ordering::Relaxed), 0);
        Ok(())
    }

    #[tokio::test]
    async fn non_pdf_keeps_metadata_with_reason() -> TestResult {
        let lib = library(b"<html>Unavailable</html>".to_vec())?;
        let i = &lib.importer;
        let ImportOutcome::MetadataOnly { paper, reason } = i.import(ARXIV, None).await? else {
            return Err("expected metadata only".into());
        };
        assert_eq!(reason, Some(DownloadError::NotPdf.to_string()));
        assert_eq!(i.papers.get(paper).await?.status, PaperStatus::MetadataOnly);
        assert_eq!(i.jobs.active_count().await?, 0);
        Ok(())
    }

    #[tokio::test]
    async fn failed_save_does_not_reserve_digest() -> TestResult {
        let mut lib = library(pdf()?)?;
        let i = &mut lib.importer;
        i.files = i.files.clone().with_max_file_bytes(1);
        let ImportOutcome::MetadataOnly {
            paper,
            reason: Some(_),
        } = i.import(ARXIV, None).await?
        else {
            return Err("expected metadata only".into());
        };
        assert!(i.papers.get(paper).await?.content_hash.is_none());
        assert!(i.files.path_for(paper).await?.is_none());
        assert_eq!(i.jobs.active_count().await?, 0);
        Ok(())
    }

    #[tokio::test]
    async fn identical_bytes_reuse_original_without_an_extra_row_or_job() -> TestResult {
        let lib = library(pdf()?)?;
        let i = &lib.importer;
        let ImportOutcome::Queued { paper } = i.import(ARXIV, None).await? else {
            return Err("expected queued paper".into());
        };
        let topic = i.topics.create(TopicName::new("Shared")?, None).await?;
        assert_eq!(
            i.import("1810.04805", Some(topic)).await?,
            ImportOutcome::Duplicate { existing: paper }
        );
        assert_eq!(i.topics.papers_in(topic).await?, [paper]);
        assert_eq!(i.jobs.active_count().await?, 1);
        let other = domain::values::ArxivId::parse("1810.04805")?;
        assert!(
            i.papers
                .find_duplicate(None, Some(&other), None, None)
                .await?
                .is_none()
        );
        Ok(())
    }
}
