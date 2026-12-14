//! Stores paper records and applies metadata and ingestion-state changes.

use std::{collections::BTreeSet, str::FromStr};

use domain::{
    dto::PaperSummary,
    enums::{MetadataSource, PaperStatus},
    ids::{PaperId, TopicId},
    settings::IngestSettings,
    values::{ArxivId, Doi, PublicationYear},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::FromSql};
use time::OffsetDateTime;

use crate::{
    db::{Db, StoreError},
    files::provisional_title,
    timestamp,
};

const PAPER_NOT_FOUND: StoreError = StoreError::NotFound { entity: "paper" };
const SUMMARY_BY_ID: &str =
    "SELECT id, title, abstract, year, status, failure_reason FROM paper WHERE id = ?1";

/// Identifiers for a topic paper with indexed body text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyBodyPaper {
    pub id: PaperId,
    pub title: String,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub openalex_id: Option<String>,
}

/// Reads eligible papers in paper ID order within the caller's database snapshot.
/// A fixed empty scope yields no papers. An absent scope covers the current topic.
///
/// # Errors
/// Returns a storage error if the query fails.
pub fn ready_body_papers(
    db: &Connection,
    topic: TopicId,
    scope: Option<&[PaperId]>,
) -> Result<Vec<ReadyBodyPaper>, StoreError> {
    let fixed_ids = scope.map(|ids| ids.iter().copied().collect::<BTreeSet<_>>());
    let mut statement = db.prepare(
        "SELECT p.id,p.title,p.doi,p.arxiv_id,p.openalex_id
         FROM topic_paper AS tp JOIN paper AS p ON p.id=tp.paper_id
         WHERE tp.topic_id=?1 AND p.status='ready' AND EXISTS(
             SELECT 1 FROM passage
             WHERE paper_id=p.id AND in_references=0 AND length(text)>0
         )
         ORDER BY p.id",
    )?;
    let papers = statement.query_map([topic.get()], |row| {
        Ok(ReadyBodyPaper {
            id: PaperId::new(row.get(0)?),
            title: row.get(1)?,
            doi: row.get(2)?,
            arxiv_id: row.get(3)?,
            openalex_id: row.get(4)?,
        })
    })?;
    let mut eligible = Vec::new();
    for paper in papers {
        let paper = paper?;
        if fixed_ids.as_ref().is_none_or(|ids| ids.contains(&paper.id)) {
            eligible.push(paper);
        }
    }
    Ok(eligible)
}

pub(crate) fn ready_body_ids(
    db: &Connection,
    topic: TopicId,
    ids: &[PaperId],
) -> Result<Vec<PaperId>, StoreError> {
    let mut statement = db.prepare(
        "SELECT EXISTS(
            SELECT 1 FROM topic_paper AS tp JOIN paper AS p ON p.id=tp.paper_id
            WHERE tp.topic_id=?1 AND tp.paper_id=?2 AND p.status='ready' AND EXISTS(
                SELECT 1 FROM passage
                WHERE paper_id=p.id AND in_references=0 AND length(text)>0
            )
        )",
    )?;
    let mut eligible = Vec::with_capacity(ids.len());
    for &id in ids {
        let exists = statement.query_row(params![topic.get(), id.get()], |row| row.get(0))?;
        if exists {
            eligible.push(id);
        }
    }
    Ok(eligible)
}

/// A new paper and any metadata already available for it.
#[derive(Debug, Clone)]
pub struct NewPaper {
    /// Display title. Uploads can start with a provisional title such as the sanitized file name.
    pub title: String,
    /// Abstract, when known.
    pub abstract_text: Option<String>,
    /// Publication year, when known.
    pub year: Option<PublicationYear>,
    /// Normalized DOI, when known.
    pub doi: Option<Doi>,
    /// Normalized arXiv ID, when known.
    pub arxiv_id: Option<ArxivId>,
    /// Canonical OpenAlex work ID, when known.
    pub openalex_id: Option<String>,
    /// Lowercase hexadecimal SHA-256 of the PDF, when available.
    pub content_hash: Option<String>,
    /// Initial ingestion status.
    pub status: PaperStatus,
    /// Source of the initial bibliographic metadata.
    pub metadata_source: MetadataSource,
    /// Number of PDF pages, when known.
    pub page_count: Option<u32>,
}

impl NewPaper {
    /// Creates a paper with a title and an otherwise empty set of metadata.
    #[must_use]
    pub fn new(
        title: impl Into<String>,
        status: PaperStatus,
        metadata_source: MetadataSource,
    ) -> Self {
        Self {
            title: title.into(),
            abstract_text: None,
            year: None,
            doi: None,
            arxiv_id: None,
            openalex_id: None,
            content_hash: None,
            status,
            metadata_source,
            page_count: None,
        }
    }
}

/// Values to apply to an existing paper. An omitted value leaves the corresponding field alone.
#[derive(Debug, Clone, Default)]
pub struct MetadataUpdate {
    /// Updated display title.
    pub title: Option<String>,
    /// Updated abstract.
    pub abstract_text: Option<String>,
    /// Updated publication year.
    pub year: Option<PublicationYear>,
    /// Updated normalized DOI.
    pub doi: Option<Doi>,
    /// Updated normalized arXiv ID.
    pub arxiv_id: Option<ArxivId>,
    /// Updated canonical OpenAlex work ID.
    pub openalex_id: Option<String>,
    /// SHA-256 digest of the attached PDF, encoded as lowercase hexadecimal.
    pub content_hash: Option<String>,
    /// Page count observed when extracting the attached PDF.
    pub page_count: Option<u32>,
}

/// A stored paper record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paper {
    /// Paper identifier.
    pub id: PaperId,
    /// Display title.
    pub title: String,
    /// Abstract, when known.
    pub abstract_text: Option<String>,
    /// Publication year, when known.
    pub year: Option<PublicationYear>,
    /// Normalized DOI, when known.
    pub doi: Option<Doi>,
    /// Normalized arXiv ID, when known.
    pub arxiv_id: Option<ArxivId>,
    /// Canonical OpenAlex work ID, when known.
    pub openalex_id: Option<String>,
    /// Lowercase hexadecimal SHA-256 of the PDF, when present.
    pub content_hash: Option<String>,
    /// Current ingestion status.
    pub status: PaperStatus,
    /// Plain-language failure reason for a failed paper.
    pub failure_reason: Option<String>,
    /// Row-wide source used to compare automatic bibliographic updates.
    pub metadata_source: MetadataSource,
    /// Column names protected from automatic bibliographic updates.
    pub user_edited_fields: BTreeSet<String>,
    /// Number of PDF pages, when known.
    pub page_count: Option<u32>,
    /// When the paper was created.
    pub created_at: OffsetDateTime,
    /// When the paper was last updated.
    pub updated_at: OffsetDateTime,
}

/// Reads and writes papers through a shared database handle.
#[derive(Debug, Clone)]
pub struct PaperRepo {
    db: Db,
    max_pages: i64,
}

impl PaperRepo {
    /// The database shared with the pipeline's reference and graph repositories.
    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Creates a paper repository with the default ingestion page limit.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self {
            db,
            max_pages: IngestSettings::default().max_pages,
        }
    }

    /// Uses the application's configured ingestion page limit for new page counts.
    #[must_use]
    pub fn with_max_pages(mut self, max_pages: i64) -> Self {
        self.max_pages = max_pages;
        self
    }

    /// Inserts a paper and returns its SQLite ID.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid input, including a disallowed
    /// initial status, [`StoreError::Conflict`] for a duplicate identifier or digest,
    /// or a database error.
    pub async fn insert(&self, paper: NewPaper) -> Result<PaperId, StoreError> {
        if !paper.status.is_valid_initial() {
            return Err(corrupt(format!(
                "invalid initial paper status: {}",
                paper.status.as_str()
            )));
        }
        let now = OffsetDateTime::now_utc();
        nonblank(&paper.title, "paper title")?;
        validate_year(paper.year.map(PublicationYear::get), now.year())?;
        validate_identifiers(paper.openalex_id.as_deref(), paper.content_hash.as_deref())?;
        validate_page_count(paper.page_count, self.max_pages)?;
        let now = timestamp::encode(now)?;

        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "INSERT INTO paper
                         (title, abstract, year, doi, arxiv_id, openalex_id, content_hash,
                          status, metadata_source, page_count, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
                )?;
                let id = statement.insert(params![
                    paper.title,
                    paper.abstract_text,
                    paper.year.map(PublicationYear::get),
                    paper.doi.as_ref().map(Doi::as_str),
                    paper.arxiv_id.as_ref().map(ArxivId::as_str),
                    paper.openalex_id,
                    paper.content_hash,
                    paper.status.as_str(),
                    paper.metadata_source.as_str(),
                    paper.page_count,
                    now,
                ])?;
                Ok(PaperId::new(id))
            })
            .await
    }

    /// Looks up the first match by DOI, arXiv ID, OpenAlex ID, then PDF digest.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for a malformed OpenAlex ID or digest,
    /// or a database error.
    pub async fn find_duplicate(
        &self,
        doi: Option<&Doi>,
        arxiv_id: Option<&ArxivId>,
        openalex_id: Option<&str>,
        content_hash: Option<&str>,
    ) -> Result<Option<PaperId>, StoreError> {
        validate_identifiers(openalex_id, content_hash)?;
        let doi = doi.map(|doi| doi.as_str().to_owned());
        let arxiv_id = arxiv_id.map(|id| id.as_str().to_owned());
        let openalex_id = openalex_id.map(str::to_owned);
        let content_hash = content_hash.map(str::to_owned);

        self.db
            .call(move |db| {
                let id = db
                    .query_row(
                        "SELECT id FROM (
                             SELECT id, 1 AS priority FROM paper WHERE doi = ?1
                             UNION ALL SELECT id, 2 FROM paper WHERE arxiv_id = ?2
                             UNION ALL SELECT id, 3 FROM paper WHERE openalex_id = ?3
                             UNION ALL SELECT id, 4 FROM paper WHERE content_hash = ?4
                         ) ORDER BY priority LIMIT 1",
                        params![doi, arxiv_id, openalex_id, content_hash],
                        |row| row.get(0),
                    )
                    .optional()?;
                Ok(id.map(PaperId::new))
            })
            .await
    }

    /// Reads the paper row and its edited-field set.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, [`StoreError::Corrupt`]
    /// for invalid stored values, or a database error.
    pub async fn get(&self, id: PaperId) -> Result<Paper, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                let paper = read_paper(&transaction, id, OffsetDateTime::now_utc().year())?;
                transaction.commit()?;
                Ok(paper)
            })
            .await
    }

    /// Lists existing papers in the supplied ID order, skipping missing IDs.
    ///
    /// Authors and job stages are filled in by the library service (T057).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid stored values or a database error.
    pub async fn list(&self, ids: &[PaperId]) -> Result<Vec<PaperSummary>, StoreError> {
        let ids = ids.to_vec();
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                let current_year = OffsetDateTime::now_utc().year();
                let mut papers = Vec::with_capacity(ids.len());
                {
                    let mut statement = transaction.prepare(SUMMARY_BY_ID)?;
                    for id in ids {
                        if let Some(row) = statement.query([id.get()])?.next()? {
                            papers.push(read_summary(row, current_year)?);
                        }
                    }
                }
                transaction.commit()?;
                Ok(papers)
            })
            .await
    }

    /// Lists the papers in a topic in paper ID order.
    ///
    /// Authors and job stages are filled in by the library service (T057).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid stored values or a database error.
    pub async fn list_in_topic(&self, topic_id: TopicId) -> Result<Vec<PaperSummary>, StoreError> {
        self.db
            .call(move |db| {
                let current_year = OffsetDateTime::now_utc().year();
                let mut statement = db.prepare(
                    "SELECT p.id, p.title, p.abstract, p.year, p.status, p.failure_reason
                     FROM topic_paper AS tp JOIN paper AS p ON p.id = tp.paper_id
                     WHERE tp.topic_id = ?1 ORDER BY p.id",
                )?;
                let papers = statement
                    .query_and_then([topic_id.get()], |row| read_summary(row, current_year))?;
                papers.collect()
            })
            .await
    }

    /// Returns requested papers with ready body text in this topic, in request order.
    ///
    /// # Errors
    /// Returns a storage error if the query fails.
    pub async fn ready_body_ids(
        &self,
        topic: TopicId,
        ids: &[PaperId],
    ) -> Result<Vec<PaperId>, StoreError> {
        let ids = ids.to_vec();
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                ready_body_ids(&transaction, topic, &ids)
            })
            .await
    }

    /// Applies supplied metadata and records fields edited by the user.
    ///
    /// Automatic updates can fill missing fields and replace populated fields at equal
    /// or higher precedence than the stored source. The schema has one source per row,
    /// so that source also guards populated fields inherited from a weaker source.
    /// A manual edit protects only its supplied fields and keeps the existing automatic
    /// source for the rest. PDF digests and page counts follow the overwrite rules
    /// and leave the bibliographic source unchanged when supplied alone.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, [`StoreError::Corrupt`]
    /// for invalid input or stored values, [`StoreError::Conflict`] for a duplicate
    /// identifier or digest, or a database error.
    pub async fn apply_metadata(
        &self,
        id: PaperId,
        update: MetadataUpdate,
        source: MetadataSource,
    ) -> Result<(), StoreError> {
        let max_pages = self.max_pages;
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let now = OffsetDateTime::now_utc();
                let mut paper = read_paper(&transaction, id, now.year())?;
                // Older uploads recorded the filename as PDF-sourced metadata.
                let provisional = source == MetadataSource::Llm
                    && paper.metadata_source == MetadataSource::Pdf
                    && update.title.is_some()
                    && transaction
                        .query_row(
                            "SELECT original_name FROM paper_file WHERE paper_id = ?1",
                            [id.get()],
                            |row| row.get::<_, String>(0),
                        )
                        .optional()?
                        .is_some_and(|filename| provisional_title(&filename) == paper.title);
                let mut merge = MetadataMerge {
                    source,
                    can_replace: precedence(source) >= precedence(paper.metadata_source),
                    edited: &paper.user_edited_fields,
                    new_edits: Vec::new(),
                    accepted: false,
                };

                if let Some(title) = merge.take("title", update.title, !provisional) {
                    nonblank(&title, "paper title")?;
                    paper.title = title;
                }
                paper.abstract_text = merge
                    .take("abstract", update.abstract_text, paper.abstract_text.is_some())
                    .or(paper.abstract_text);
                if let Some(year) = merge.take("year", update.year, paper.year.is_some()) {
                    paper.year = validate_year(Some(year.get()), now.year())?;
                }
                paper.doi = merge.take("doi", update.doi, paper.doi.is_some()).or(paper.doi);
                paper.arxiv_id = merge
                    .take("arxiv_id", update.arxiv_id, paper.arxiv_id.is_some())
                    .or(paper.arxiv_id);
                let openalex_id = merge.take("openalex_id", update.openalex_id, paper.openalex_id.is_some());
                if merge.accepted && source != MetadataSource::User && merge.can_replace {
                    paper.metadata_source = source;
                }
                let content_hash =
                    merge.take("content_hash", update.content_hash, paper.content_hash.is_some());
                let page_count =
                    merge.take("page_count", update.page_count, paper.page_count.is_some());
                if !merge.accepted {
                    return Ok(());
                }
                validate_identifiers(openalex_id.as_deref(), content_hash.as_deref())?;
                validate_page_count(page_count, max_pages)?;

                transaction.execute(
                    "UPDATE paper
                     SET title = ?1, abstract = ?2, year = ?3, doi = ?4, arxiv_id = ?5,
                         openalex_id = ?6, content_hash = ?7, page_count = ?8,
                         metadata_source = ?9, updated_at = ?10
                     WHERE id = ?11",
                    params![
                        paper.title,
                        paper.abstract_text,
                        paper.year.map(PublicationYear::get),
                        paper.doi.as_ref().map(Doi::as_str),
                        paper.arxiv_id.as_ref().map(ArxivId::as_str),
                        openalex_id.or(paper.openalex_id),
                        content_hash.or(paper.content_hash),
                        page_count.or(paper.page_count),
                        paper.metadata_source.as_str(),
                        timestamp::encode(now)?,
                        id.get(),
                    ],
                )?;
                for field in merge.new_edits {
                    transaction.execute(
                        "UPDATE paper SET user_edited_fields = json_insert(user_edited_fields, '$[#]', ?1)
                         WHERE id = ?2",
                        params![field, id.get()],
                    )?;
                }
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// After running jobs have been marked interrupted, fail stranded papers in one update.
    ///
    /// # Errors
    /// Returns a database or timestamp error if the update fails.
    pub async fn fail_stranded(&self, reason: &str) -> Result<(), StoreError> {
        let reason = reason.to_owned();
        validate_failure_reason(PaperStatus::Failed, Some(&reason))?;
        self.db
            .call(move |db| {
                db.execute(
                    "UPDATE paper SET status = 'failed', failure_reason = ?1, updated_at = ?2
                 WHERE status = 'processing' AND NOT EXISTS (
                     SELECT 1 FROM job WHERE paper_id = paper.id AND status = 'queued'
                 )",
                    params![reason, timestamp::encode(OffsetDateTime::now_utc())?],
                )?;
                Ok(())
            })
            .await
    }

    /// Changes ingestion status if permitted by the domain state machine.
    ///
    /// Supply a plain-language reason when entering `Failed`. Other transitions clear it.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, [`StoreError::Corrupt`]
    /// for an invalid transition, missing failure reason, or invalid stored status,
    /// or a database error.
    pub async fn set_status(
        &self,
        id: PaperId,
        new: PaperStatus,
        failure_reason: Option<String>,
    ) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let current: String = transaction
                    .query_row("SELECT status FROM paper WHERE id = ?1", [id.get()], |row| row.get(0))
                    .optional()?
                    .ok_or(PAPER_NOT_FOUND)?;
                let current: PaperStatus = parse_enum(&current)?;
                if !current.can_transition_to(new) {
                    return Err(corrupt(format!(
                        "cannot change paper status from {} to {}",
                        current.as_str(),
                        new.as_str(),
                    )));
                }
                let reason = failure_reason.filter(|_| new == PaperStatus::Failed);
                validate_failure_reason(new, reason.as_deref())?;
                transaction.execute(
                    "UPDATE paper SET status = ?1, failure_reason = ?2, updated_at = ?3 WHERE id = ?4",
                    params![new.as_str(), reason, timestamp::encode(OffsetDateTime::now_utc())?, id.get()],
                )?;
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Deletes a paper and returns its stored PDF file name if it is now unreferenced.
    ///
    /// SQLite applies the reference and membership cascades. Explicit conversation
    /// scopes are pruned in the same transaction. The caller removes the returned
    /// file from disk after this method succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, [`StoreError::Corrupt`]
    /// for an invalid stored file name, or a database error.
    pub async fn delete(&self, id: PaperId) -> Result<Option<String>, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let name: Option<String> = transaction
                    .query_row(
                        "SELECT f.stored_name FROM paper_file AS f
                         WHERE f.paper_id = ?1 AND NOT EXISTS (
                             SELECT 1 FROM paper_file AS other
                             WHERE other.stored_name = f.stored_name AND other.paper_id <> f.paper_id
                         )",
                        [id.get()],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(name) = &name
                    && !name.strip_suffix(".pdf").is_some_and(is_digest)
                {
                    return Err(corrupt("invalid stored PDF file name"));
                }
                if transaction.execute("DELETE FROM paper WHERE id = ?1", [id.get()])? == 0 {
                    return Err(PAPER_NOT_FOUND);
                }
                transaction.execute(
                    "UPDATE conversation
                     SET scope_paper_ids = (
                         SELECT json_group_array(scope_paper_ids -> scoped.key ORDER BY scoped.key)
                         FROM json_each(scope_paper_ids) AS scoped
                         WHERE scoped.type <> 'integer' OR scoped.value <> ?1
                     )
                     WHERE EXISTS (
                         SELECT 1 FROM json_each(scope_paper_ids) AS scoped
                         WHERE scoped.type = 'integer' AND scoped.value = ?1
                     )",
                    [id.get()],
                )?;
                transaction.commit()?;
                Ok(name)
            })
            .await
    }
}

// FR-004 (data-model.md): user > scholarly identifier > PDF metadata > LLM.
fn precedence(source: MetadataSource) -> u8 {
    match source {
        MetadataSource::User => 3,
        MetadataSource::Identifier => 2,
        MetadataSource::Pdf => 1,
        MetadataSource::Llm => 0,
    }
}

struct MetadataMerge<'a> {
    source: MetadataSource,
    can_replace: bool,
    edited: &'a BTreeSet<String>,
    new_edits: Vec<&'static str>,
    accepted: bool,
}

impl MetadataMerge<'_> {
    fn take<T>(&mut self, field: &'static str, incoming: Option<T>, populated: bool) -> Option<T> {
        let incoming = incoming?;
        let edited = self.edited.contains(field);
        if self.source == MetadataSource::User {
            if !edited {
                self.new_edits.push(field);
            }
        } else if edited || (populated && !self.can_replace) {
            return None;
        }
        self.accepted = true;
        Some(incoming)
    }
}

fn read_paper(db: &Connection, id: PaperId, current_year: i32) -> Result<Paper, StoreError> {
    let mut statement = db.prepare("SELECT * FROM paper WHERE id = ?1")?;
    let mut rows = statement.query([id.get()])?;
    let row = rows.next()?.ok_or(PAPER_NOT_FOUND)?;
    let status = parse_enum(&column::<String>(row, "status")?)?;
    let failure_reason: Option<String> = column(row, "failure_reason")?;
    validate_failure_reason(status, failure_reason.as_deref())?;
    let openalex_id: Option<String> = column(row, "openalex_id")?;
    let content_hash: Option<String> = column(row, "content_hash")?;
    validate_identifiers(openalex_id.as_deref(), content_hash.as_deref())?;

    Ok(Paper {
        id,
        title: read_title(row)?,
        abstract_text: column(row, "abstract")?,
        year: validate_year(column(row, "year")?, current_year)?,
        doi: read_identifier(row, "doi", Doi::as_str)?,
        arxiv_id: read_identifier(row, "arxiv_id", ArxivId::as_str)?,
        openalex_id,
        content_hash,
        status,
        failure_reason,
        metadata_source: parse_enum(&column::<String>(row, "metadata_source")?)?,
        user_edited_fields: read_user_edits(db, id)?,
        page_count: column(row, "page_count")?,
        created_at: timestamp::decode(&column::<String>(row, "created_at")?)?,
        updated_at: timestamp::decode(&column::<String>(row, "updated_at")?)?,
    })
}

fn read_summary(row: &Row<'_>, current_year: i32) -> Result<PaperSummary, StoreError> {
    let status = parse_enum(&column::<String>(row, "status")?)?;
    let failure_reason: Option<String> = column(row, "failure_reason")?;
    validate_failure_reason(status, failure_reason.as_deref())?;
    Ok(PaperSummary {
        id: PaperId::new(column(row, "id")?),
        title: read_title(row)?,
        authors: Vec::new(),
        year: validate_year(column(row, "year")?, current_year)?.map(PublicationYear::get),
        abstract_text: column(row, "abstract")?,
        status,
        stage: None,
        failure_reason,
    })
}

fn read_title(row: &Row<'_>) -> Result<String, StoreError> {
    let title = column::<String>(row, "title")?;
    nonblank(&title, "paper title")?;
    Ok(title)
}

fn read_identifier<T: FromStr>(
    row: &Row<'_>,
    name: &str,
    as_str: impl Fn(&T) -> &str,
) -> Result<Option<T>, StoreError> {
    column::<Option<String>>(row, name)?
        .map(|stored| {
            let value = stored
                .parse()
                .map_err(|_| corrupt(format!("invalid paper {name}")))?;
            if as_str(&value) != stored {
                return Err(corrupt(format!("paper {name} is not normalized")));
            }
            Ok(value)
        })
        .transpose()
}

fn read_user_edits(db: &Connection, id: PaperId) -> Result<BTreeSet<String>, StoreError> {
    let mut statement = db.prepare(
        "SELECT entry.type, entry.value
         FROM paper JOIN json_each(paper.user_edited_fields) AS entry WHERE paper.id = ?1",
    )?;
    let fields = statement.query_and_then([id.get()], |row| {
        if column::<String>(row, "type")? != "text" {
            return Err(corrupt("paper user_edited_fields must contain field names"));
        }
        let field = column::<String>(row, "value")?;
        nonblank(&field, "user-edited field name")?;
        Ok(field)
    })?;
    fields.collect()
}

fn column<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T, StoreError> {
    row.get(name)
        .map_err(|error| corrupt(format!("paper column {name}: {error}")))
}

fn parse_enum<T: FromStr>(text: &str) -> Result<T, StoreError>
where
    T::Err: std::fmt::Display,
{
    text.parse().map_err(|error| corrupt(format!("{error}")))
}

fn nonblank(value: &str, name: &str) -> Result<(), StoreError> {
    if value.trim().is_empty() || value.contains('\0') {
        return Err(corrupt(format!(
            "{name} must contain nonblank text without NUL"
        )));
    }
    Ok(())
}

fn validate_year(
    year: Option<i32>,
    current_year: i32,
) -> Result<Option<PublicationYear>, StoreError> {
    year.map(|year| {
        PublicationYear::new(year, current_year).map_err(|error| corrupt(error.to_string()))
    })
    .transpose()
}

fn validate_page_count(page_count: Option<u32>, max_pages: i64) -> Result<(), StoreError> {
    if page_count.is_some_and(|pages| i64::from(pages) > max_pages) {
        return Err(corrupt(format!(
            "paper exceeds the configured limit of {max_pages} pages"
        )));
    }
    Ok(())
}

fn validate_failure_reason(status: PaperStatus, reason: Option<&str>) -> Result<(), StoreError> {
    if status == PaperStatus::Failed {
        nonblank(reason.unwrap_or_default(), "paper failure reason")?;
    }
    Ok(())
}

fn validate_identifiers(
    openalex_id: Option<&str>,
    content_hash: Option<&str>,
) -> Result<(), StoreError> {
    if openalex_id.is_some_and(|id| {
        !id.strip_prefix('W').is_some_and(|digits| {
            !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())
        })
    }) {
        return Err(corrupt("OpenAlex work ID must be W followed by digits"));
    }
    if content_hash.is_some_and(|hash| !is_digest(hash)) {
        return Err(corrupt(
            "PDF digest must be 64 lowercase hexadecimal characters",
        ));
    }
    Ok(())
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn corrupt(what: impl Into<String>) -> StoreError {
    StoreError::Corrupt { what: what.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn new_paper(title: &str) -> NewPaper {
        NewPaper::new(title, PaperStatus::Processing, MetadataSource::Llm)
    }

    #[tokio::test]
    async fn round_trips_all_fields_and_accepts_a_provisional_title()
    -> Result<(), Box<dyn std::error::Error>> {
        let repo = PaperRepo::new(Db::open_in_memory()?);
        let doi = Doi::parse("https://doi.org/10.1234/Paper")?;
        let arxiv_id = ArxivId::parse("2401.01234v2")?;
        let year = PublicationYear::new(2024, 2026)?;
        let id = repo
            .insert(NewPaper {
                title: "Published paper".to_owned(),
                abstract_text: Some("Abstract".to_owned()),
                year: Some(year),
                doi: Some(doi.clone()),
                arxiv_id: Some(arxiv_id.clone()),
                openalex_id: Some("W2912799928".to_owned()),
                content_hash: Some(HASH.to_owned()),
                status: PaperStatus::Processing,
                metadata_source: MetadataSource::Identifier,
                page_count: Some(500),
            })
            .await?;
        let paper = repo.get(id).await?;
        assert_eq!(paper.id, id);
        assert_eq!(paper.title, "Published paper");
        assert_eq!(paper.abstract_text.as_deref(), Some("Abstract"));
        assert_eq!(paper.year, Some(year));
        assert_eq!(paper.doi, Some(doi));
        assert_eq!(paper.arxiv_id, Some(arxiv_id));
        assert_eq!(paper.openalex_id.as_deref(), Some("W2912799928"));
        assert_eq!(paper.content_hash.as_deref(), Some(HASH));
        assert_eq!(paper.page_count, Some(500));
        assert_eq!(paper.metadata_source, MetadataSource::Identifier);
        assert_eq!(paper.status, PaperStatus::Processing);
        assert_eq!(paper.failure_reason, None);
        assert!(paper.user_edited_fields.is_empty());
        assert_eq!(paper.created_at, paper.updated_at);

        let provisional = repo.insert(new_paper("submitted.pdf")).await?;
        assert_eq!(repo.get(provisional).await?.title, "submitted.pdf");
        repo.apply_metadata(
            provisional,
            MetadataUpdate {
                title: Some("Resolved title".to_owned()),
                ..Default::default()
            },
            MetadataSource::Llm,
        )
        .await?;
        assert_eq!(repo.get(provisional).await?.title, "Resolved title");
        Ok(())
    }

    #[tokio::test]
    async fn identifier_lookup_and_unique_constraints_use_the_specified_priority()
    -> Result<(), Box<dyn std::error::Error>> {
        let repo = PaperRepo::new(Db::open_in_memory()?);
        let doi = Doi::parse("doi:10.1234/Title")?;
        let arxiv_id = ArxivId::parse("arXiv:2401.01234v2")?;
        let patches = [
            NewPaper {
                doi: Some(doi.clone()),
                ..new_paper("DOI")
            },
            NewPaper {
                arxiv_id: Some(arxiv_id.clone()),
                ..new_paper("arXiv")
            },
            NewPaper {
                openalex_id: Some("W100".to_owned()),
                ..new_paper("OpenAlex")
            },
            NewPaper {
                content_hash: Some(HASH.to_owned()),
                ..new_paper("Digest")
            },
        ];
        let mut ids = Vec::new();
        for input in patches {
            ids.push(repo.insert(input.clone()).await?);
            assert!(matches!(
                repo.insert(input).await,
                Err(StoreError::Conflict { .. })
            ));
        }
        for (doi, arxiv_id, openalex_id, hash, id) in [
            (
                Some(&doi),
                Some(&arxiv_id),
                Some("W100"),
                Some(HASH),
                ids[0],
            ),
            (None, Some(&arxiv_id), Some("W100"), Some(HASH), ids[1]),
            (None, None, Some("W100"), Some(HASH), ids[2]),
            (None, None, None, Some(HASH), ids[3]),
        ] {
            assert_eq!(
                repo.find_duplicate(doi, arxiv_id, openalex_id, hash)
                    .await?,
                Some(id)
            );
        }
        assert_eq!(
            repo.find_duplicate(None, None, Some("W999"), None).await?,
            None
        );
        assert_eq!(repo.find_duplicate(None, None, None, None).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn metadata_obeys_precedence_for_each_source_pair() -> Result<(), StoreError> {
        use MetadataSource::{Identifier, Llm, Pdf, User};

        let repo = PaperRepo::new(Db::open_in_memory()?);
        let sources = [Llm, Pdf, Identifier, User];
        for (old_rank, old_source) in sources.into_iter().enumerate() {
            for (new_rank, new_source) in sources.into_iter().enumerate() {
                let id = repo
                    .insert(NewPaper::new(
                        "Original",
                        PaperStatus::MetadataOnly,
                        old_source,
                    ))
                    .await?;
                let before = repo.get(id).await?;
                repo.apply_metadata(
                    id,
                    MetadataUpdate {
                        title: Some("Replacement".to_owned()),
                        ..Default::default()
                    },
                    new_source,
                )
                .await?;
                let after = repo.get(id).await?;
                if new_rank < old_rank {
                    assert_eq!(after, before);
                } else {
                    assert_eq!(after.title, "Replacement");
                    assert_eq!(
                        after.metadata_source,
                        if new_source == User {
                            old_source
                        } else {
                            new_source
                        },
                    );
                    assert_eq!(
                        after.user_edited_fields.contains("title"),
                        new_source == User
                    );
                }
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn manual_edits_protect_only_edited_fields_and_allow_later_corrections()
    -> Result<(), StoreError> {
        use MetadataSource::{Identifier, Llm, Pdf, User};

        let repo = PaperRepo::new(Db::open_in_memory()?);
        let id = repo.insert(new_paper("Provisional")).await?;
        for (source, title) in [(User, "Manual"), (User, "Revised manual")] {
            repo.apply_metadata(
                id,
                MetadataUpdate {
                    title: Some(title.to_owned()),
                    ..Default::default()
                },
                source,
            )
            .await?;
        }
        repo.apply_metadata(
            id,
            MetadataUpdate {
                title: Some("Identifier title".to_owned()),
                abstract_text: Some("Scholarly abstract".to_owned()),
                ..Default::default()
            },
            Identifier,
        )
        .await?;
        repo.apply_metadata(
            id,
            MetadataUpdate {
                title: Some("PDF title".to_owned()),
                abstract_text: Some("PDF abstract".to_owned()),
                page_count: Some(42),
                content_hash: Some(HASH.to_owned()),
                ..Default::default()
            },
            Pdf,
        )
        .await?;
        repo.apply_metadata(
            id,
            MetadataUpdate {
                openalex_id: Some("W100".to_owned()),
                ..Default::default()
            },
            Llm,
        )
        .await?;

        let paper = repo.get(id).await?;
        assert_eq!(paper.title, "Revised manual");
        assert_eq!(paper.abstract_text.as_deref(), Some("Scholarly abstract"));
        assert_eq!(paper.openalex_id.as_deref(), Some("W100"));
        assert_eq!(paper.page_count, Some(42));
        assert_eq!(paper.content_hash.as_deref(), Some(HASH));
        assert_eq!(paper.metadata_source, Identifier);
        assert_eq!(
            paper.user_edited_fields,
            BTreeSet::from(["title".to_owned()])
        );
        Ok(())
    }

    #[tokio::test]
    async fn conflicting_metadata_keeps_the_entire_paper_unchanged()
    -> Result<(), Box<dyn std::error::Error>> {
        let repo = PaperRepo::new(Db::open_in_memory()?);
        let doi = Doi::parse("10.1234/duplicate")?;
        repo.insert(NewPaper {
            doi: Some(doi.clone()),
            ..new_paper("Other")
        })
        .await?;
        let id = repo.insert(new_paper("Original")).await?;
        let before = repo.get(id).await?;
        let result = repo
            .apply_metadata(
                id,
                MetadataUpdate {
                    title: Some("Manual edit".to_owned()),
                    doi: Some(doi),
                    ..Default::default()
                },
                MetadataSource::User,
            )
            .await;
        assert!(matches!(result, Err(StoreError::Conflict { .. })));
        assert_eq!(repo.get(id).await?, before);
        Ok(())
    }

    #[tokio::test]
    async fn validates_initial_status_title_and_page_limit() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = PaperRepo::new(db.clone());
        for invalid in [
            NewPaper {
                status: PaperStatus::Ready,
                ..new_paper("Ready")
            },
            NewPaper {
                status: PaperStatus::Failed,
                ..new_paper("Failed")
            },
            NewPaper {
                page_count: Some(501),
                ..new_paper("Long")
            },
            new_paper(" \t "),
        ] {
            assert!(matches!(
                repo.insert(invalid).await,
                Err(StoreError::Corrupt { .. })
            ));
        }

        let id = PaperRepo::new(db)
            .with_max_pages(501)
            .insert(NewPaper {
                page_count: Some(501),
                ..new_paper("Configured limit")
            })
            .await?;
        let before = repo.get(id).await?;
        let result = repo
            .apply_metadata(
                id,
                MetadataUpdate {
                    page_count: Some(502),
                    ..Default::default()
                },
                MetadataSource::Pdf,
            )
            .await;
        assert!(matches!(result, Err(StoreError::Corrupt { .. })));
        assert_eq!(repo.get(id).await?, before);
        Ok(())
    }

    #[tokio::test]
    async fn refused_status_transitions_leave_the_row_unchanged() -> Result<(), StoreError> {
        let repo = PaperRepo::new(Db::open_in_memory()?);
        let id = repo
            .insert(NewPaper::new(
                "Article",
                PaperStatus::MetadataOnly,
                MetadataSource::Identifier,
            ))
            .await?;
        let before = repo.get(id).await?;
        assert!(repo.set_status(id, PaperStatus::Ready, None).await.is_err());
        assert_eq!(repo.get(id).await?, before);

        repo.set_status(id, PaperStatus::Processing, None).await?;
        let processing = repo.get(id).await?;
        assert_eq!(processing.status, PaperStatus::Processing);
        for reason in [None, Some(" \n ".to_owned())] {
            assert!(
                repo.set_status(id, PaperStatus::Failed, reason)
                    .await
                    .is_err()
            );
            assert_eq!(repo.get(id).await?, processing);
        }
        repo.set_status(
            id,
            PaperStatus::Failed,
            Some("The PDF is encrypted.".to_owned()),
        )
        .await?;
        assert_eq!(
            repo.get(id).await?.failure_reason.as_deref(),
            Some("The PDF is encrypted.")
        );
        repo.set_status(id, PaperStatus::Processing, None).await?;
        repo.set_status(id, PaperStatus::Ready, None).await?;
        let ready = repo.get(id).await?;
        assert_eq!(ready.status, PaperStatus::Ready);
        assert_eq!(ready.failure_reason, None);
        repo.set_status(id, PaperStatus::Processing, None).await?;
        Ok(())
    }

    #[tokio::test]
    async fn summaries_use_requested_order_and_topic_membership() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = PaperRepo::new(db.clone());
        let first = repo.insert(new_paper("First")).await?;
        let second = repo.insert(new_paper("Second")).await?;
        let third = repo.insert(new_paper("Third")).await?;
        let topic = db.call(move |db| {
            let topic = test_topic(db)?;
            db.execute(
                "INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (?1, ?2, ?4), (?1, ?3, ?4)",
                params![topic.get(), third.get(), first.get(), timestamp::encode(OffsetDateTime::UNIX_EPOCH)?],
            )?;
            Ok(topic)
        }).await?;

        let listed = repo.list(&[second, PaperId::new(-1), first]).await?;
        assert_eq!(
            listed.iter().map(|paper| paper.id).collect::<Vec<_>>(),
            [second, first]
        );
        assert!(
            listed
                .iter()
                .all(|paper| paper.authors.is_empty() && paper.stage.is_none())
        );
        let in_topic = repo.list_in_topic(topic).await?;
        assert_eq!(
            in_topic.iter().map(|paper| paper.id).collect::<Vec<_>>(),
            [first, third]
        );
        assert!(repo.list(&[]).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn deletion_cascades_membership_and_attachment_and_keeps_other_papers()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = PaperRepo::new(db.clone());
        let id = repo.insert(new_paper("Delete")).await?;
        let other = repo.insert(new_paper("Keep")).await?;
        let name = format!("{HASH}.pdf");
        let stored_name = name.clone();
        let topic = db.call(move |db| {
            let topic = test_topic(db)?;
            db.execute(
                "INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (?1, ?2, ?3)",
                params![topic.get(), id.get(), timestamp::encode(OffsetDateTime::UNIX_EPOCH)?],
            )?;
            db.execute(
                "INSERT INTO paper_file (paper_id, stored_name, original_name, size_bytes)
                 VALUES (?1, ?2, 'Uploaded.pdf', 100)",
                params![id.get(), stored_name],
            )?;
            db.execute(
                "INSERT INTO reference (citing_paper_id, ordinal, raw_text, matched_paper_id, match_method, source)
                 VALUES (?1, 0, 'Citation', ?2, 'title', 'parsed')",
                params![other.get(), id.get()],
            )?;
            Ok(topic)
        }).await?;
        assert_eq!(repo.delete(id).await?, Some(name));
        assert!(matches!(
            repo.get(id).await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        assert!(matches!(
            repo.delete(id).await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        assert!(repo.list_in_topic(topic).await?.is_empty());
        assert_eq!(repo.get(other).await?.title, "Keep");
        db.call(move |db| {
            let file_count: i64 =
                db.query_row("SELECT count(*) FROM paper_file", [], |row| row.get(0))?;
            assert_eq!(file_count, 0);
            let match_id: Option<i64> = db.query_row(
                "SELECT matched_paper_id FROM reference WHERE citing_paper_id = ?1",
                [other.get()],
                |row| row.get(0),
            )?;
            assert_eq!(match_id, None);
            Ok(())
        })
        .await?;
        assert_eq!(repo.delete(other).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn stored_metadata_is_validated_when_decoding() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = PaperRepo::new(db.clone());
        let id = repo.insert(new_paper("Stored")).await?;
        db.call(move |db| {
            db.execute(
                "UPDATE paper SET doi = '10.1234/UPPERCASE' WHERE id = ?1",
                [id.get()],
            )?;
            Ok(())
        })
        .await?;
        assert!(matches!(
            repo.get(id).await,
            Err(StoreError::Corrupt { .. })
        ));
        db.call(move |db| {
            db.execute(
                "UPDATE paper SET doi = NULL, user_edited_fields = '[1]' WHERE id = ?1",
                [id.get()],
            )?;
            Ok(())
        })
        .await?;
        assert!(matches!(
            repo.get(id).await,
            Err(StoreError::Corrupt { .. })
        ));
        Ok(())
    }

    fn test_topic(db: &Connection) -> Result<TopicId, StoreError> {
        let now = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
        let mut statement = db.prepare(
            "INSERT INTO topic (name, name_key, created_at, updated_at)
             VALUES ('Topic', 'topic', ?1, ?1)",
        )?;
        let id = statement.insert([now])?;
        Ok(TopicId::new(id))
    }
}
