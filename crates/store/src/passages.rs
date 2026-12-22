//! Stores passages and embeddings. SQLite triggers keep the FTS index in sync.

use domain::{
    dto::CitationView,
    ids::{PaperId, PassageId, TopicId},
};
use rusqlite::{
    Connection, OptionalExtension, Row, Statement, TransactionBehavior, params,
    types::{FromSql, ValueRef},
};

use crate::{
    db::{Db, StoreError},
    embedding,
};

/// Maximum number of passages accepted in one paper's chunk batch.
pub const MAX_PASSAGES_PER_PAPER: usize = 20_000;

const BY_ID: &str = "SELECT id, paper_id, ordinal, section, page_start, page_end,
                            char_start, char_end, text, embedding, in_references
                     FROM passage WHERE id = ?1";

/// A passage to insert when replacing a paper's chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPassage {
    /// Zero-based order within the paper.
    pub ordinal: i64,
    /// One-based first page.
    pub page_start: i64,
    /// One-based last page.
    pub page_end: i64,
    /// Start offset into the paper's full extracted text.
    pub char_start: i64,
    /// End offset into the paper's full extracted text.
    pub char_end: i64,
    /// Section heading, when known.
    pub section: Option<String>,
    /// Extracted passage text.
    pub text: String,
    /// Whether the passage is in the paper's references section.
    pub is_reference: bool,
}

/// A stored passage with its location and optional embedding.
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    /// Passage identifier.
    pub id: PassageId,
    /// Paper containing the passage.
    pub paper_id: PaperId,
    /// Zero-based order within the paper.
    pub ordinal: i64,
    /// One-based first page.
    pub page_start: i64,
    /// One-based last page.
    pub page_end: i64,
    /// Start offset into the paper's full extracted text.
    pub char_start: i64,
    /// End offset into the paper's full extracted text.
    pub char_end: i64,
    /// Section heading, when known.
    pub section: Option<String>,
    /// Extracted passage text.
    pub text: String,
    /// Whether the passage is in the paper's references section.
    pub is_reference: bool,
    /// Decoded embedding, if it has been computed.
    pub embedding: Option<Vec<f32>>,
}

/// Reads and writes passages through a shared database handle.
#[derive(Debug, Clone)]
pub struct PassageRepo {
    db: Db,
}

impl PassageRepo {
    /// Creates a passage repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Restore indexed body passages after an appendix heading without changing their IDs.
    ///
    /// # Errors
    /// Returns a storage error if the boundary overlaps a passage or a write fails.
    pub async fn restore_appendix(
        &self,
        paper: PaperId,
        start: i64,
        heading: String,
    ) -> Result<usize, StoreError> {
        self.db.call(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM passage JOIN paper ON paper.id=passage.paper_id
                    WHERE paper_id=?1 AND char_start=?2 AND section=?3 AND paper.status='ready')",
                params![paper.get(),start,heading], |row| row.get::<_,bool>(0),
            )? {
                return Err(StoreError::NotFound { entity: "indexed appendix heading on a ready paper" });
            }
            if tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM passage WHERE paper_id=?1 AND in_references=1 AND char_start<?2 AND char_end>?2)",
                params![paper.get(),start], |row| row.get::<_,bool>(0),
            )? {
                return Err(StoreError::Corrupt { what: "a passage crosses the appendix boundary".into() });
            }
            let changed = tx.execute(
                "UPDATE passage SET in_references=0 WHERE paper_id=?1 AND in_references=1 AND char_start>=?2",
                params![paper.get(),start],
            )?;
            if changed > 0 {
                crate::connections::mark_paper_graph_dirty(&tx,paper)?;
            }
            tx.commit()?;
            Ok(changed)
        }).await
    }

    /// Replaces a paper's passage batch atomically and returns new IDs in ordinal order.
    ///
    /// Accepts up to [`MAX_PASSAGES_PER_PAPER`] passages. Ordinals must be unique
    /// and contiguous from zero, even when the input arrives out of order.
    /// An empty batch clears the paper's passages. Exact body text keeps named
    /// vectors. FTS and citation links are updated in the same transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, [`StoreError::Corrupt`]
    /// for an invalid batch or exhausted ID range, or a database error.
    pub async fn replace_for_paper(
        &self,
        paper: PaperId,
        mut passages: Vec<NewPassage>,
    ) -> Result<Vec<PassageId>, StoreError> {
        validate_batch(&mut passages)?;

        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                // Capture the maximum before deletion because SQLite can reuse row IDs.
                let mut last_id: i64 = transaction
                    .query_row(
                        "SELECT coalesce((SELECT max(id) FROM passage), 0)
                         FROM paper WHERE id = ?1",
                        [paper.get()],
                        |row| row.get(0),
                    )
                    .optional()?
                    .ok_or(StoreError::NotFound { entity: "paper" })?;
                last_id = last_id.max(0);

                // Stage only named vectors for this revision. Fresh IDs still detach old citations.
                transaction.execute_batch(
                    "CREATE TEMP TABLE reusable_vectors (
                         text TEXT NOT NULL, model TEXT NOT NULL, vector BLOB NOT NULL,
                         PRIMARY KEY(text,model)
                     ) WITHOUT ROWID;",
                )?;
                let reusable = transaction.execute(
                    "INSERT OR IGNORE INTO reusable_vectors
                     SELECT p.text, v.model, v.vector FROM passage p
                     JOIN passage_local_vector v ON p.id=v.passage_id
                     WHERE p.paper_id=?1 AND p.in_references=0 AND p.section IS NOT ?2",
                    params![paper.get(), domain::dto::IMAGE_REGION_SECTION],
                )?;
                transaction.execute("DELETE FROM passage WHERE paper_id = ?1", [paper.get()])?;
                let mut ids = Vec::with_capacity(passages.len());
                {
                    let mut insert = transaction.prepare(
                        "INSERT INTO passage
                            (id, paper_id, ordinal, section, page_start, page_end,
                             char_start, char_end, text, in_references)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    )?;
                    for passage in passages {
                        last_id = last_id.checked_add(1).ok_or_else(|| StoreError::Corrupt {
                            what: "passage ID range exhausted".to_owned(),
                        })?;
                        insert.execute(params![
                            last_id,
                            paper.get(),
                            passage.ordinal,
                            passage.section,
                            passage.page_start,
                            passage.page_end,
                            passage.char_start,
                            passage.char_end,
                            passage.text,
                            passage.is_reference,
                        ])?;
                        ids.push(PassageId::new(last_id));
                    }
                }
                if reusable > 0 {
                    transaction.execute(
                        "INSERT INTO passage_local_vector(passage_id,model,vector)
                         SELECT p.id,v.model,v.vector FROM passage p
                         JOIN reusable_vectors v ON v.text=p.text
                         WHERE p.paper_id=?1 AND p.in_references=0 AND p.section IS NOT ?2",
                        params![paper.get(), domain::dto::IMAGE_REGION_SECTION],
                    )?;
                }
                transaction.execute_batch("DROP TABLE temp.reusable_vectors;")?;
                crate::connections::invalidate_passage_evidence(&transaction, paper)?;
                crate::connections::mark_paper_graph_dirty(&transaction, paper)?;
                transaction.commit()?;
                Ok(ids)
            })
            .await
    }

    /// Reads one passage by ID.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing passage, [`StoreError::Corrupt`]
    /// for an invalid stored value, or a database error.
    pub async fn get(&self, id: PassageId) -> Result<Passage, StoreError> {
        self.db
            .call(move |db| fetch_passage(&mut db.prepare(BY_ID)?, id))
            .await
    }

    /// Tests a citation against the live body text and location in this topic.
    ///
    /// # Errors
    /// Returns a storage error if the query fails.
    pub async fn current_citation(
        &self,
        topic: TopicId,
        citation: &CitationView,
    ) -> Result<bool, StoreError> {
        let citation = citation.clone();
        self.db
            .call(move |db| current_citation(db, topic, &citation))
            .await
    }

    /// Reads passages in the requested order, including repeated IDs.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] if any ID is missing, [`StoreError::Corrupt`]
    /// for an invalid stored value, or a database error.
    pub async fn get_many(&self, ids: &[PassageId]) -> Result<Vec<Passage>, StoreError> {
        let ids = ids.to_vec();
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                let passages = {
                    let mut statement = transaction.prepare(BY_ID)?;
                    ids.into_iter()
                        .map(|id| fetch_passage(&mut statement, id))
                        .collect::<Result<Vec<_>, _>>()?
                };
                transaction.commit()?;
                Ok(passages)
            })
            .await
    }

    /// Lists a paper's passages in ordinal order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid stored value or a database error.
    pub async fn for_paper(&self, paper: PaperId) -> Result<Vec<Passage>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT id, paper_id, ordinal, section, page_start, page_end,
                            char_start, char_end, text, embedding, in_references
                     FROM passage WHERE paper_id = ?1 ORDER BY ordinal",
                )?;
                let rows = statement.query_and_then([paper.get()], read_passage)?;
                rows.collect()
            })
            .await
    }

    /// Counts stored passages for a paper, returning zero when it has no rows.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails or the count cannot be represented.
    pub async fn count_for_paper(&self, paper: PaperId) -> Result<usize, StoreError> {
        self.db
            .call(move |db| {
                let count: i64 = db.query_one(
                    "SELECT count(*) FROM passage WHERE paper_id = ?1",
                    [paper.get()],
                    |row| row.get(0),
                )?;
                usize::try_from(count).map_err(|_| StoreError::Corrupt {
                    what: format!("passage count {count} cannot be represented"),
                })
            })
            .await
    }

    /// Sets embeddings for all requested passages in one transaction.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid vector, [`StoreError::NotFound`]
    /// for a missing passage, or a database error. Any failure rolls back the batch.
    pub async fn set_embeddings(
        &self,
        embeddings: &[(PassageId, Vec<f32>)],
    ) -> Result<(), StoreError> {
        let encoded = embeddings
            .iter()
            .map(|(id, vector)| Ok((*id, embedding::encode(vector)?)))
            .collect::<Result<Vec<_>, StoreError>>()?;
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                {
                    let mut statement =
                        transaction.prepare("UPDATE passage SET embedding = ?1 WHERE id = ?2")?;
                    for (id, blob) in encoded {
                        if statement.execute(params![blob, id.get()])? == 0 {
                            return Err(StoreError::NotFound { entity: "passage" });
                        }
                    }
                }
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Lists the IDs and text of non-reference passages awaiting embeddings, in ordinal order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid stored values or a database error.
    pub async fn missing_embeddings(
        &self,
        paper: PaperId,
    ) -> Result<Vec<(PassageId, String)>, StoreError> {
        self.missing_model_embeddings(paper, None).await
    }

    /// Count pending text without fetching it. Empty scope means all ready topic papers.
    ///
    /// # Errors
    /// Returns a storage error if the index cannot be read.
    pub async fn missing_model_count(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        model: &'static str,
    ) -> Result<i64, StoreError> {
        let ids = (!scope.is_empty()).then(|| serde_json::json!(scope).to_string());
        self.db
            .call(move |db| {
                Ok(db.query_row(
                    "SELECT count(*) FROM topic_paper tp
                 JOIN paper ON paper.id=tp.paper_id
                 JOIN passage p ON p.paper_id=paper.id
                 WHERE tp.topic_id=?1 AND paper.status='ready'
                   AND (?2 IS NULL OR p.paper_id IN (SELECT value FROM json_each(?2)))
                   AND p.in_references=0 AND p.section IS NOT ?3 AND NOT EXISTS (
                       SELECT 1 FROM passage_local_vector WHERE passage_id=p.id AND model=?4
                   )",
                    params![topic.get(), ids, domain::dto::IMAGE_REGION_SECTION, model],
                    |row| row.get(0),
                )?)
            })
            .await
    }

    /// Lists body passages without a vector in the requested local namespace or legacy index.
    ///
    /// # Errors
    /// Returns a storage error if the eligible passages cannot be read.
    pub async fn missing_model_embeddings(
        &self,
        paper: PaperId,
        local_model: Option<&str>,
    ) -> Result<Vec<(PassageId, String)>, StoreError> {
        let model = local_model.map(str::to_owned);
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT id, text FROM passage
                     WHERE paper_id = ?1 AND in_references = 0 AND section IS NOT ?3 AND
                        CASE WHEN ?2 IS NULL THEN embedding IS NULL ELSE NOT EXISTS (
                            SELECT 1 FROM passage_local_vector WHERE passage_id = passage.id AND model = ?2
                        ) END
                     ORDER BY ordinal",
                )?;
                let rows = statement.query_and_then(params![paper.get(), model, domain::dto::IMAGE_REGION_SECTION], |row| {
                    Ok((
                        PassageId::new(read_column(row, "id")?),
                        read_column(row, "text")?,
                    ))
                })?;
                rows.collect()
            })
            .await
    }

    /// Store vectors for the exact passage text that was embedded.
    ///
    /// # Errors
    /// Returns a storage error if encoding or committing the batch fails.
    pub async fn set_local_embeddings(
        &self,
        model: &str,
        inputs: &[(PassageId, String)],
        vectors: Vec<Vec<f32>>,
    ) -> Result<(), StoreError> {
        if inputs.len() != vectors.len() {
            return Err(StoreError::Corrupt {
                what: "Local embedding batch size mismatch".into(),
            });
        }
        let model = model.to_owned();
        let batch = inputs
            .iter()
            .zip(vectors)
            .map(|((id, text), vector)| {
                Ok((*id, text.clone(), embedding::encode_named(&model, &vector)?))
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        self.db.call(move |db| {
            let tx = db.transaction()?;
            {
                let mut statement = tx.prepare(
                    "INSERT OR REPLACE INTO passage_local_vector (passage_id, model, vector)
                     SELECT id, ?1, ?2 FROM passage WHERE id = ?3 AND text = ?4 AND in_references = 0",
                )?;
                for (id, text, blob) in batch {
                    statement.execute(params![model, blob, id.get(), text])?;
                }
            }
            tx.commit()?;
            Ok(())
        }).await
    }

    /// Lists topic embeddings as (passage ID, paper ID, vector, reference flag).
    ///
    /// Includes all embedded passages in the topic. Callers apply paper status and
    /// reference filters for retrieval. Rows are ordered by paper ID and ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid stored embedding or reference
    /// flag, or a database error.
    pub async fn embeddings_for_topic(
        &self,
        topic: TopicId,
    ) -> Result<Vec<(PassageId, PaperId, Vec<f32>, bool)>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT p.id, p.paper_id, p.embedding, p.in_references
                     FROM topic_paper AS tp JOIN passage AS p ON p.paper_id = tp.paper_id
                     WHERE tp.topic_id = ?1 AND p.embedding IS NOT NULL
                     ORDER BY p.paper_id, p.ordinal",
                )?;
                let rows = statement.query_and_then([topic.get()], |row| {
                    Ok((
                        PassageId::new(read_column(row, "id")?),
                        PaperId::new(read_column(row, "paper_id")?),
                        decode_embedding(row.get_ref("embedding")?)?,
                        read_reference_flag(row)?,
                    ))
                })?;
                rows.collect()
            })
            .await
    }
}

/// Tests a citation's source, location and excerpt in the caller's database snapshot.
///
/// # Errors
/// Returns a storage error if the query fails.
pub fn current_citation(
    db: &Connection,
    topic: TopicId,
    citation: &CitationView,
) -> Result<bool, StoreError> {
    let (Some(paper), Some(passage)) = (citation.paper_id, citation.passage_id) else {
        return Ok(false);
    };
    if citation.quote.trim().is_empty() {
        return Ok(false);
    }
    Ok(
        live_body_source(db, topic, paper, passage)?.is_some_and(|(first, last, text)| {
            let page = if first == last {
                first.to_string()
            } else {
                format!("{first}–{last}")
            };
            citation.page == page && text.contains(&citation.quote)
        }),
    )
}

pub(crate) fn live_body_source(
    db: &Connection,
    topic: TopicId,
    paper: PaperId,
    passage: PassageId,
) -> Result<Option<(i64, i64, String)>, StoreError> {
    Ok(db
        .query_row(
            "SELECT ps.page_start,ps.page_end,ps.text
         FROM passage AS ps JOIN paper AS p ON p.id=ps.paper_id
         JOIN topic_paper AS tp ON tp.paper_id=p.id
         WHERE tp.topic_id=?1 AND p.id=?2 AND ps.id=?3 AND p.status='ready'
             AND ps.in_references=0 AND length(ps.text)>0",
            params![topic.get(), paper.get(), passage.get()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

fn validate_batch(passages: &mut [NewPassage]) -> Result<(), StoreError> {
    if passages.len() > MAX_PASSAGES_PER_PAPER {
        return Err(StoreError::Corrupt {
            what: format!("passage batch exceeds the limit of {MAX_PASSAGES_PER_PAPER}"),
        });
    }

    passages.sort_unstable_by_key(|passage| passage.ordinal);
    for (passage, expected_ordinal) in passages.iter().zip(0_i64..) {
        let violation = if passage.ordinal != expected_ordinal {
            "ordinals must be unique and contiguous from zero"
        } else if passage.page_start < 1 || passage.page_end < passage.page_start {
            "page range must be one-based and ordered"
        } else if passage.char_start < 0 || passage.char_end < passage.char_start {
            "character offsets must be nonnegative and ordered"
        } else if passage.text.is_empty() {
            "passage text must be non-empty"
        } else {
            continue;
        };
        return Err(StoreError::Corrupt {
            what: format!(
                "invalid passage at ordinal {}: {violation}",
                passage.ordinal
            ),
        });
    }
    Ok(())
}

fn fetch_passage(statement: &mut Statement<'_>, id: PassageId) -> Result<Passage, StoreError> {
    let mut rows = statement.query([id.get()])?;
    let row = rows
        .next()?
        .ok_or(StoreError::NotFound { entity: "passage" })?;
    read_passage(row)
}

pub(crate) fn read_passage(row: &Row<'_>) -> Result<Passage, StoreError> {
    let embedding = match row.get_ref("embedding")? {
        ValueRef::Null => None,
        blob => Some(decode_embedding(blob)?),
    };
    Ok(Passage {
        id: PassageId::new(read_column(row, "id")?),
        paper_id: PaperId::new(read_column(row, "paper_id")?),
        ordinal: read_column(row, "ordinal")?,
        section: read_column(row, "section")?,
        page_start: read_column(row, "page_start")?,
        page_end: read_column(row, "page_end")?,
        char_start: read_column(row, "char_start")?,
        char_end: read_column(row, "char_end")?,
        text: read_column(row, "text")?,
        embedding,
        is_reference: read_reference_flag(row)?,
    })
}

fn decode_embedding(value: ValueRef<'_>) -> Result<Vec<f32>, StoreError> {
    let ValueRef::Blob(bytes) = value else {
        return Err(StoreError::Corrupt {
            what: "passage embedding is not a BLOB".to_owned(),
        });
    };
    embedding::decode(bytes)
}

fn read_reference_flag(row: &Row<'_>) -> Result<bool, StoreError> {
    match read_column(row, "in_references")? {
        0_i64 => Ok(false),
        1 => Ok(true),
        flag => Err(StoreError::Corrupt {
            what: format!("invalid passage reference flag {flag}"),
        }),
    }
}

fn read_column<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T, StoreError> {
    row.get(name).map_err(|error| StoreError::Corrupt {
        what: format!("invalid passage {name}: {error}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timestamp;
    use time::OffsetDateTime;

    const PAPER: PaperId = PaperId::new(1);
    const OTHER_PAPER: PaperId = PaperId::new(2);
    const TOPIC: TopicId = TopicId::new(1);

    async fn test_repo() -> Result<PassageRepo, StoreError> {
        let db = Db::open_in_memory()?;
        db.call(|db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "INSERT INTO paper (id, title, status, metadata_source, created_at, updated_at)
                 VALUES (?1, 'Paper One', 'processing', 'user', ?3, ?3),
                        (?2, 'Paper Two', 'ready', 'user', ?3, ?3)",
                params![PAPER.get(), OTHER_PAPER.get(), at],
            )?;
            db.execute(
                "INSERT INTO topic (id, name, name_key, created_at, updated_at)
                 VALUES (?1, 'Topic One', 'topic one', ?2, ?2)",
                params![TOPIC.get(), at],
            )?;
            db.execute(
                "INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (?1, ?2, ?3)",
                params![TOPIC.get(), PAPER.get(), at],
            )?;
            Ok(())
        })
        .await?;
        Ok(PassageRepo::new(db))
    }

    fn passage(ordinal: i64, text: &str) -> NewPassage {
        NewPassage {
            ordinal,
            page_start: 1,
            page_end: 2,
            char_start: 0,
            char_end: 50,
            section: Some("Methods".to_owned()),
            text: text.to_owned(),
            is_reference: false,
        }
    }

    async fn fts_matches(
        repo: &PassageRepo,
        term: &'static str,
    ) -> Result<Vec<PassageId>, StoreError> {
        repo.db
            .call(move |db| {
                let mut statement =
                    db.prepare("SELECT rowid FROM passage_fts WHERE passage_fts MATCH ?1")?;
                let rows = statement.query_map([term], |row| Ok(PassageId::new(row.get(0)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })
            .await
    }

    #[tokio::test]
    async fn appendix_repair_preserves_ids_and_bibliography() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let reference = NewPassage {
            is_reference: true,
            section: Some("References".into()),
            ..passage(0, "Bibliography entry")
        };
        let appendix = NewPassage {
            is_reference: true,
            section: Some("Appendix A".into()),
            char_start: 52,
            char_end: 99,
            ..passage(1, "Appendix evidence")
        };
        let ids = repo
            .replace_for_paper(PAPER, vec![reference, appendix])
            .await?;
        assert!(
            repo.restore_appendix(PAPER, 52, "Appendix A".into())
                .await
                .is_err()
        );
        crate::papers::PaperRepo::new(repo.db.clone())
            .set_status(PAPER, domain::enums::PaperStatus::Ready, None)
            .await?;
        assert!(
            repo.restore_appendix(PAPER, 52, "Wrong heading".into())
                .await
                .is_err()
        );
        assert_eq!(
            repo.restore_appendix(PAPER, 52, "Appendix A".into())
                .await?,
            1
        );
        assert_eq!(
            repo.restore_appendix(PAPER, 52, "Appendix A".into())
                .await?,
            0
        );
        let updated = repo.get_many(&ids).await?;
        assert_eq!(
            updated
                .iter()
                .map(|passage| passage.is_reference)
                .collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(fts_matches(&repo, "evidence").await?, ids[1..]);
        Ok(())
    }

    #[tokio::test]
    async fn reads_locations_in_ordinal_order() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let first = passage(0, "A result with Unicode: λ.");
        let second = NewPassage {
            page_start: 4,
            page_end: 4,
            char_start: 53,
            char_end: 99,
            section: None,
            is_reference: true,
            ..passage(1, "A citation")
        };
        let ids = repo
            .replace_for_paper(PAPER, vec![second, first.clone()])
            .await?;
        let [one, two] = ids.as_slice() else {
            panic!("expected two passage IDs");
        };
        assert_eq!(repo.count_for_paper(PAPER).await?, 2);
        assert_eq!(
            repo.get(*one).await?,
            Passage {
                id: *one,
                paper_id: PAPER,
                ordinal: 0,
                page_start: 1,
                page_end: 2,
                char_start: 0,
                char_end: 50,
                section: first.section,
                text: first.text,
                is_reference: false,
                embedding: None,
            },
        );
        let ordered = repo.for_paper(PAPER).await?;
        assert_eq!(ordered.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
        let reference = repo.get(*two).await?;
        assert!(reference.is_reference);
        assert_eq!(reference.section, None);
        assert_eq!((reference.page_start, reference.page_end), (4, 4));
        assert_eq!((reference.char_start, reference.char_end), (53, 99));
        Ok(())
    }

    #[tokio::test]
    async fn replacement_and_paper_deletion_update_fts() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let old = repo
            .replace_for_paper(PAPER, vec![passage(0, "gravity")])
            .await?;
        let [old_id] = old.as_slice() else {
            panic!("expected one passage ID");
        };
        repo.set_embeddings(&[(*old_id, vec![0.5; embedding::EMBEDDING_DIMS])])
            .await?;
        assert_eq!(fts_matches(&repo, "gravity").await?, old);
        assert!(repo.missing_embeddings(PAPER).await?.is_empty());

        let new = repo
            .replace_for_paper(PAPER, vec![passage(0, "photons")])
            .await?;
        let [new_id] = new.as_slice() else {
            panic!("expected one passage ID");
        };
        assert_ne!(old_id, new_id);
        assert!(matches!(
            repo.get(*old_id).await,
            Err(StoreError::NotFound { entity: "passage" })
        ));
        assert_eq!(repo.count_for_paper(PAPER).await?, 1);
        assert_eq!(
            repo.missing_embeddings(PAPER).await?,
            vec![(*new_id, "photons".to_owned())]
        );
        assert_eq!(fts_matches(&repo, "photons").await?, new);
        assert!(fts_matches(&repo, "gravity").await?.is_empty());

        repo.db
            .call(|db| {
                db.execute("DELETE FROM paper WHERE id = ?1", [PAPER.get()])?;
                Ok(())
            })
            .await?;
        assert_eq!(repo.count_for_paper(PAPER).await?, 0);
        assert!(fts_matches(&repo, "photons").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn rejects_invalid_batches_without_replacing_existing_passages() -> Result<(), StoreError>
    {
        let repo = test_repo().await?;
        let original = repo
            .replace_for_paper(PAPER, vec![passage(0, "gravity")])
            .await?;
        let invalid_batches = [
            vec![passage(0, "one"), passage(0, "duplicate")],
            vec![passage(0, "one"), passage(2, "gap")],
            vec![passage(-1, "negative ordinal")],
            vec![passage(1, "nonzero first ordinal")],
            vec![NewPassage {
                page_start: 0,
                ..passage(0, "zero page")
            }],
            vec![NewPassage {
                page_end: 0,
                ..passage(0, "backwards page range")
            }],
            vec![NewPassage {
                char_start: -1,
                ..passage(0, "negative offset")
            }],
            vec![NewPassage {
                char_start: 51,
                ..passage(0, "backwards offsets")
            }],
            vec![passage(0, "")],
        ];
        for batch in invalid_batches {
            assert!(matches!(
                repo.replace_for_paper(PAPER, batch).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert_eq!(repo.count_for_paper(PAPER).await?, 1);
        assert_eq!(fts_matches(&repo, "gravity").await?, original);
        Ok(())
    }

    #[tokio::test]
    async fn failed_insert_rolls_back_deletion_and_fts_changes() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let original = repo
            .replace_for_paper(PAPER, vec![passage(0, "gravity")])
            .await?;
        repo.db
            .call(|db| {
                db.execute_batch(
                    "CREATE TEMP TRIGGER reject_second_passage BEFORE INSERT ON passage
                     WHEN new.ordinal = 1 BEGIN
                         SELECT RAISE(ABORT, 'test insertion failure');
                     END;",
                )?;
                Ok(())
            })
            .await?;
        assert!(
            repo.replace_for_paper(PAPER, vec![passage(0, "photons"), passage(1, "quarks")])
                .await
                .is_err()
        );
        assert_eq!(repo.count_for_paper(PAPER).await?, 1);
        assert_eq!(fts_matches(&repo, "gravity").await?, original);
        assert!(fts_matches(&repo, "photons").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn empty_batch_clears_passages_only_for_an_existing_paper() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        repo.replace_for_paper(PAPER, vec![passage(0, "gravity")])
            .await?;
        assert!(repo.replace_for_paper(PAPER, vec![]).await?.is_empty());
        assert_eq!(repo.count_for_paper(PAPER).await?, 0);
        assert!(fts_matches(&repo, "gravity").await?.is_empty());
        let missing = PaperId::new(42);
        assert!(matches!(
            repo.replace_for_paper(missing, vec![]).await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_batches_over_cap_before_checking_ordinals() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let original = repo
            .replace_for_paper(PAPER, vec![passage(0, "gravity")])
            .await?;
        let oversize = vec![passage(0, "extra"); MAX_PASSAGES_PER_PAPER + 1];
        assert!(matches!(
            repo.replace_for_paper(PAPER, oversize).await,
            Err(StoreError::Corrupt { what }) if what.contains(&MAX_PASSAGES_PER_PAPER.to_string())
        ));
        assert_eq!(repo.count_for_paper(PAPER).await?, 1);
        assert_eq!(fts_matches(&repo, "gravity").await?, original);
        Ok(())
    }

    #[tokio::test]
    async fn get_many_preserves_order_and_repetitions_and_reports_missing_ids()
    -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let ids = repo
            .replace_for_paper(PAPER, vec![passage(0, "one"), passage(1, "two")])
            .await?;
        let [one, two] = ids.as_slice() else {
            panic!("expected two passage IDs");
        };
        let requested = [*two, *one, *two];
        let passages = repo.get_many(&requested).await?;
        assert_eq!(
            passages.into_iter().map(|p| p.id).collect::<Vec<_>>(),
            requested
        );
        assert!(repo.get_many(&[]).await?.is_empty());
        assert!(matches!(
            repo.get_many(&[*one, PassageId::new(42)]).await,
            Err(StoreError::NotFound { entity: "passage" })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn embeds_passages_atomically_and_lists_remaining_text() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let ids = repo
            .replace_for_paper(PAPER, vec![passage(0, "first"), passage(1, "second")])
            .await?;
        let [one, two] = ids.as_slice() else {
            panic!("expected two passage IDs");
        };
        let vector = vec![0.5; embedding::EMBEDDING_DIMS];
        let before = vec![(*one, "first".to_owned()), (*two, "second".to_owned())];
        assert_eq!(repo.missing_embeddings(PAPER).await?, before);
        assert!(matches!(
            repo.set_embeddings(&[(*one, vector.clone()), (*two, vec![1.0])])
                .await,
            Err(StoreError::Corrupt { .. })
        ));
        assert!(matches!(
            repo.set_embeddings(&[(*one, vector.clone()), (PassageId::new(42), vector.clone())])
                .await,
            Err(StoreError::NotFound { entity: "passage" })
        ));
        assert_eq!(repo.missing_embeddings(PAPER).await?, before);

        repo.set_embeddings(&[(*one, vector.clone())]).await?;
        assert_eq!(repo.get(*one).await?.embedding, Some(vector));
        assert_eq!(
            repo.missing_embeddings(PAPER).await?,
            vec![(*two, "second".to_owned())]
        );
        assert_eq!(fts_matches(&repo, "first").await?, vec![*one]);
        Ok(())
    }

    #[tokio::test]
    async fn rebuilding_reuses_only_exact_named_body_vectors() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let ids = repo
            .replace_for_paper(PAPER, vec![passage(0, "same"), passage(1, "edit")])
            .await?;
        let model = domain::settings::BGE_M3;
        let inputs = repo.missing_model_embeddings(PAPER, Some(model)).await?;
        repo.set_local_embeddings(model, &inputs, vec![vec![0.3; 1024]; 2])
            .await?;
        let new = repo
            .replace_for_paper(PAPER, vec![passage(0, "edited"), passage(1, "same")])
            .await?;
        assert!(ids.iter().all(|id| !new.contains(id)));
        assert_eq!(
            repo.missing_model_embeddings(PAPER, Some(model)).await?,
            vec![(new[0], "edited".into())]
        );
        assert_eq!(
            repo.missing_model_embeddings(PAPER, Some(domain::settings::BGE_LARGE))
                .await?
                .len(),
            2
        );
        Ok(())
    }

    #[tokio::test]
    async fn topic_embeddings_include_reference_flag_and_exclude_other_papers_and_nulls()
    -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let mut reference = passage(1, "references");
        reference.is_reference = true;
        let ids = repo
            .replace_for_paper(
                PAPER,
                vec![passage(0, "body"), reference, passage(2, "pending")],
            )
            .await?;
        let [body, reference, _pending] = ids.as_slice() else {
            panic!("expected three passage IDs");
        };
        let other = repo
            .replace_for_paper(OTHER_PAPER, vec![passage(0, "other")])
            .await?;
        let [other] = other.as_slice() else {
            panic!("expected one passage ID");
        };
        let body_vector = vec![0.25; embedding::EMBEDDING_DIMS];
        let reference_vector = vec![0.75; embedding::EMBEDDING_DIMS];
        repo.set_embeddings(&[
            (*body, body_vector.clone()),
            (*reference, reference_vector.clone()),
            (*other, body_vector.clone()),
        ])
        .await?;
        assert_eq!(
            repo.embeddings_for_topic(TOPIC).await?,
            vec![
                (*body, PAPER, body_vector, false),
                (*reference, PAPER, reference_vector, true)
            ],
        );
        assert!(
            repo.embeddings_for_topic(TopicId::new(42))
                .await?
                .is_empty()
        );
        Ok(())
    }

    #[tokio::test]
    async fn reports_corrupt_embedding_in_passage_and_topic_reads() -> Result<(), StoreError> {
        let repo = test_repo().await?;
        let ids = repo
            .replace_for_paper(PAPER, vec![passage(0, "body")])
            .await?;
        let [id] = ids.as_slice() else {
            panic!("expected one passage ID");
        };
        let id = *id;
        repo.db
            .call(move |db| {
                // Non-finite components pass the schema's length check.
                let mut blob = vec![0; embedding::EMBEDDING_BYTES - size_of::<f32>()];
                blob.extend_from_slice(&f32::NAN.to_le_bytes());
                db.execute(
                    "UPDATE passage SET embedding = ?1 WHERE id = ?2",
                    params![blob, id.get()],
                )?;
                Ok(())
            })
            .await?;
        assert!(matches!(
            repo.get(id).await,
            Err(StoreError::Corrupt { .. })
        ));
        assert!(matches!(
            repo.embeddings_for_topic(TOPIC).await,
            Err(StoreError::Corrupt { .. })
        ));
        Ok(())
    }
}
