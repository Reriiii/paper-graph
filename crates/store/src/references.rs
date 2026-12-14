//! Stores bibliographies and their matches to papers in the workspace.

use std::str::FromStr;

use domain::{
    dto::ReferenceSummary,
    enums::{ReferenceMatchMethod, ReferenceSource},
    ids::{PaperId, ReferenceId, TopicId},
    values::{ArxivId, Doi},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params, types::FromSql};

use crate::db::{Db, StoreError};

const MAX_REFERENCES_PER_PAPER: usize = 2_000;
const MAX_TEXT_CHARS: usize = 2_000;
const MAX_OPENALEX_ID_BYTES: usize = 2_048;

/// A bibliography entry to store before attempting to match it.
#[derive(Debug, Clone)]
pub struct NewReference {
    /// Position or numeric marker in the citing paper's bibliography.
    pub ordinal: u32,
    /// The reference entry as written.
    pub raw_text: String,
    /// The normalized DOI, when known.
    pub doi: Option<Doi>,
    /// The normalized arXiv identifier, when known.
    pub arxiv_id: Option<ArxivId>,
    /// The canonical OpenAlex work identifier, when known.
    pub openalex_id: Option<String>,
    /// The best-effort title of the cited work.
    pub title_guess: Option<String>,
    /// The best-effort name of the first author.
    pub first_author_guess: Option<String>,
    /// The best-effort publication year.
    pub year_guess: Option<i32>,
    /// Where the reference came from.
    pub source: ReferenceSource,
}

/// A stored bibliography entry and its current match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The stored entry's identifier.
    pub id: ReferenceId,
    /// The paper whose bibliography contains this entry.
    pub citing_paper_id: PaperId,
    /// Position or numeric marker in the citing paper's bibliography.
    pub ordinal: u32,
    /// The stored text of the reference entry.
    pub raw_text: String,
    /// The normalized DOI, when known.
    pub doi: Option<Doi>,
    /// The normalized arXiv identifier, when known.
    pub arxiv_id: Option<ArxivId>,
    /// The canonical OpenAlex work identifier, when known.
    pub openalex_id: Option<String>,
    /// The best-effort title of the cited work.
    pub parsed_title: Option<String>,
    /// The best-effort name of the first author.
    pub parsed_first_author: Option<String>,
    /// The best-effort publication year.
    pub parsed_year: Option<i32>,
    /// The matched workspace paper, if it still exists.
    pub matched_paper_id: Option<PaperId>,
    /// The effective method, or [`ReferenceMatchMethod::None`] when no match exists.
    pub match_method: ReferenceMatchMethod,
    /// Where the reference came from.
    pub source: ReferenceSource,
}

impl From<Reference> for ReferenceSummary {
    fn from(reference: Reference) -> Self {
        Self {
            id: reference.id,
            raw_text: reference.raw_text,
            matched_paper_id: reference.matched_paper_id,
        }
    }
}

/// Reads and writes references through a shared database handle.
#[derive(Debug, Clone)]
pub struct ReferenceRepo {
    db: Db,
}

impl ReferenceRepo {
    /// Creates a reference repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Replaces a paper's bibliography atomically. Each new entry starts unmatched.
    ///
    /// Replacement can reuse reference IDs. Read the new bibliography before matching it.
    ///
    /// Accepts up to 2,000 entries. Truncates raw text, title and first-author guesses
    /// to 2,000 Unicode scalar values each. DOI and arXiv IDs use their domain limits.
    /// OpenAlex IDs must be an uppercase W followed by digits and fit in 2,048 bytes.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing citing paper,
    /// [`StoreError::Conflict`] for duplicate ordinals, [`StoreError::Corrupt`]
    /// for an oversized batch or invalid OpenAlex ID, or an error if the write fails.
    pub async fn replace_for_paper(
        &self,
        citing: PaperId,
        references: Vec<NewReference>,
    ) -> Result<(), StoreError> {
        if references.len() > MAX_REFERENCES_PER_PAPER {
            return Err(corrupt(format!(
                "a bibliography may contain at most {MAX_REFERENCES_PER_PAPER} references"
            )));
        }

        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                require_paper(&transaction, citing)?;
                transaction.execute(
                    "DELETE FROM reference WHERE citing_paper_id = ?1",
                    [citing.get()],
                )?;
                {
                    let mut insert = transaction.prepare(
                        "INSERT INTO reference (
                            citing_paper_id, ordinal, raw_text, doi, arxiv_id, openalex_id,
                            parsed_title, parsed_first_author, parsed_year, match_method, source
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    )?;
                    for reference in &references {
                        validate_openalex_id(reference.openalex_id.as_deref())?;
                        insert.execute(params![
                            citing.get(),
                            reference.ordinal,
                            bounded_text(&reference.raw_text),
                            reference.doi.as_ref().map(Doi::as_str),
                            reference.arxiv_id.as_ref().map(ArxivId::as_str),
                            reference.openalex_id,
                            reference.title_guess.as_deref().map(bounded_text),
                            reference.first_author_guess.as_deref().map(bounded_text),
                            reference.year_guess,
                            ReferenceMatchMethod::None.as_str(),
                            reference.source.as_str(),
                        ])?;
                    }
                }
                crate::connections::mark_paper_graph_dirty(&transaction, citing)?;
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Lists a paper's bibliography in ordinal order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid stored values or an error
    /// if the read fails.
    pub async fn list_for_paper(&self, paper: PaperId) -> Result<Vec<Reference>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT * FROM reference WHERE citing_paper_id = ?1 ORDER BY ordinal",
                )?;
                statement
                    .query_and_then([paper.get()], read_reference)?
                    .collect()
            })
            .await
    }

    /// Stores an unambiguous match, or clears it when both arguments are absent.
    ///
    /// The caller resolves ambiguity and topic membership before recording a match.
    /// A supplied match method must identify how the paper was matched.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown entry or matched paper,
    /// [`StoreError::Corrupt`] for an invalid match pair or a self-match, or an
    /// error if the write fails.
    pub async fn set_match(
        &self,
        reference: ReferenceId,
        matched: Option<PaperId>,
        method: Option<ReferenceMatchMethod>,
    ) -> Result<(), StoreError> {
        let method = match (matched, method) {
            (None, None) => ReferenceMatchMethod::None,
            (Some(_), Some(method)) if method != ReferenceMatchMethod::None => method,
            _ => {
                return Err(corrupt(
                    "supply both a matched paper and a concrete match method, or omit both",
                ));
            }
        };

        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let citing = transaction
                    .query_row(
                        "SELECT citing_paper_id FROM reference WHERE id = ?1",
                        [reference.get()],
                        |row| row.get(0).map(PaperId::new),
                    )
                    .optional()?
                    .ok_or(StoreError::NotFound {
                        entity: "reference",
                    })?;

                if let Some(matched) = matched {
                    if matched == citing {
                        return Err(corrupt("a reference cannot match its citing paper"));
                    }
                    require_paper(&transaction, matched)?;
                }

                transaction.execute(
                    "UPDATE reference SET matched_paper_id = ?1, match_method = ?2 WHERE id = ?3",
                    params![matched.map(PaperId::get), method.as_str(), reference.get()],
                )?;
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Lists unmatched references from papers in a topic, ordered by paper and ordinal.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for invalid stored values or an error
    /// if the read fails.
    pub async fn unmatched_in_topic(&self, topic: TopicId) -> Result<Vec<Reference>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT r.* FROM topic_paper AS tp
                     JOIN reference AS r ON r.citing_paper_id = tp.paper_id
                     WHERE tp.topic_id = ?1 AND r.matched_paper_id IS NULL
                     ORDER BY r.citing_paper_id, r.ordinal",
                )?;
                statement
                    .query_and_then([topic.get()], read_reference)?
                    .collect()
            })
            .await
    }

    /// Returns entry IDs matching any supplied identifier, in ascending ID order.
    ///
    /// Supplying no identifiers returns an empty list. Each entry appears at most once.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid OpenAlex ID or an error
    /// if the read fails.
    pub async fn find_by_identifier(
        &self,
        doi: Option<&Doi>,
        arxiv_id: Option<&ArxivId>,
        openalex_id: Option<&str>,
    ) -> Result<Vec<ReferenceId>, StoreError> {
        if doi.is_none() && arxiv_id.is_none() && openalex_id.is_none() {
            return Ok(Vec::new());
        }
        validate_openalex_id(openalex_id)?;
        let doi = doi.map(|doi| doi.as_str().to_owned());
        let arxiv_id = arxiv_id.map(|id| id.as_str().to_owned());
        let openalex_id = openalex_id.map(str::to_owned);

        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT id FROM reference
                     WHERE doi = ?1 OR arxiv_id = ?2 OR openalex_id = ?3
                     ORDER BY id",
                )?;
                let ids = statement.query_and_then(params![doi, arxiv_id, openalex_id], |row| {
                    Ok(ReferenceId::new(column(row, "id")?))
                })?;
                ids.collect()
            })
            .await
    }
}

fn require_paper(db: &Connection, paper: PaperId) -> Result<(), StoreError> {
    let exists: bool = db.query_row(
        "SELECT EXISTS (SELECT 1 FROM paper WHERE id = ?1)",
        [paper.get()],
        |row| row.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(StoreError::NotFound { entity: "paper" })
    }
}

fn bounded_text(text: &str) -> &str {
    text.char_indices()
        .nth(MAX_TEXT_CHARS)
        .and_then(|(boundary, _)| text.get(..boundary))
        .unwrap_or(text)
}

fn validate_openalex_id(id: Option<&str>) -> Result<(), StoreError> {
    if id.is_some_and(|id| {
        id.len() > MAX_OPENALEX_ID_BYTES
            || !id.strip_prefix('W').is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())
            })
    }) {
        return Err(corrupt("invalid canonical OpenAlex work ID"));
    }
    Ok(())
}

pub(crate) fn read_reference(row: &Row<'_>) -> Result<Reference, StoreError> {
    let citing_paper_id = PaperId::new(column(row, "citing_paper_id")?);
    let matched_paper_id = column::<Option<i64>>(row, "matched_paper_id")?.map(PaperId::new);
    let stored_method: ReferenceMatchMethod = column::<String>(row, "match_method")?
        .parse()
        .map_err(|_| corrupt("invalid reference match method"))?;
    if matched_paper_id == Some(citing_paper_id)
        || (matched_paper_id.is_some() && stored_method == ReferenceMatchMethod::None)
    {
        return Err(corrupt("invalid stored reference match"));
    }
    // ON DELETE SET NULL clears the paper ID; the method column retains its old value.
    let match_method = if matched_paper_id.is_some() {
        stored_method
    } else {
        ReferenceMatchMethod::None
    };
    let openalex_id: Option<String> = column(row, "openalex_id")?;
    validate_openalex_id(openalex_id.as_deref())?;

    Ok(Reference {
        id: ReferenceId::new(column(row, "id")?),
        citing_paper_id,
        ordinal: column(row, "ordinal")?,
        raw_text: column(row, "raw_text")?,
        doi: read_identifier(row, "doi", Doi::as_str)?,
        arxiv_id: read_identifier(row, "arxiv_id", ArxivId::as_str)?,
        openalex_id,
        parsed_title: column(row, "parsed_title")?,
        parsed_first_author: column(row, "parsed_first_author")?,
        parsed_year: column(row, "parsed_year")?,
        matched_paper_id,
        match_method,
        source: column::<String>(row, "source")?
            .parse()
            .map_err(|_| corrupt("invalid reference source"))?,
    })
}

fn read_identifier<T: FromStr>(
    row: &Row<'_>,
    name: &str,
    as_str: impl Fn(&T) -> &str,
) -> Result<Option<T>, StoreError> {
    column::<Option<String>>(row, name)?
        .map(|stored| {
            let id = stored
                .parse()
                .map_err(|_| corrupt(format!("invalid reference {name}")))?;
            if as_str(&id) != stored {
                return Err(corrupt(format!("reference {name} is not normalized")));
            }
            Ok(id)
        })
        .transpose()
}

fn column<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T, StoreError> {
    row.get(name)
        .map_err(|error| corrupt(format!("cannot decode reference column {name}: {error}")))
}

fn corrupt(what: impl Into<String>) -> StoreError {
    StoreError::Corrupt { what: what.into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timestamp;
    use time::OffsetDateTime;

    const CITING: PaperId = PaperId::new(1);
    const CITED: PaperId = PaperId::new(2);
    const OUTSIDE: PaperId = PaperId::new(3);
    const TOPIC: TopicId = TopicId::new(1);

    async fn setup() -> Result<(Db, ReferenceRepo), StoreError> {
        let db = Db::open_in_memory()?;
        let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
        db.call(move |connection| {
            connection.execute(
                "INSERT INTO paper (id, title, status, metadata_source, created_at, updated_at)
                 VALUES (1, 'Citing', 'ready', 'pdf', ?1, ?1),
                        (2, 'Cited', 'metadata_only', 'identifier', ?1, ?1),
                        (3, 'Outside', 'ready', 'pdf', ?1, ?1)",
                [&at],
            )?;
            connection.execute(
                "INSERT INTO topic (id, name, name_key, created_at, updated_at)
                 VALUES (1, 'Inside', 'inside', ?1, ?1), (2, 'Outside', 'outside', ?1, ?1)",
                [&at],
            )?;
            connection.execute(
                "INSERT INTO topic_paper (topic_id, paper_id, added_at)
                 VALUES (1, 1, ?1), (1, 2, ?1), (2, 3, ?1)",
                [&at],
            )?;
            Ok(())
        })
        .await?;
        Ok((db.clone(), ReferenceRepo::new(db)))
    }

    fn entry(ordinal: u32, raw_text: &str) -> NewReference {
        NewReference {
            ordinal,
            raw_text: raw_text.to_owned(),
            doi: None,
            arxiv_id: None,
            openalex_id: None,
            title_guess: None,
            first_author_guess: None,
            year_guess: None,
            source: ReferenceSource::Parsed,
        }
    }

    #[tokio::test]
    async fn replacement_replaces_previous_entries_and_lists_by_ordinal() -> Result<(), StoreError>
    {
        let (_, repo) = setup().await?;
        repo.replace_for_paper(CITING, vec![entry(1, "Old entry")])
            .await?;
        let first = repo.list_for_paper(CITING).await?.remove(0);
        repo.set_match(first.id, Some(CITED), Some(ReferenceMatchMethod::Title))
            .await?;
        repo.replace_for_paper(CITED, vec![entry(2, "Other bibliography")])
            .await?;

        let new = vec![entry(12, "Later"), entry(4, "Earlier")];
        for _ in 0..2 {
            repo.replace_for_paper(CITING, new.clone()).await?;
            let listed = repo.list_for_paper(CITING).await?;
            assert_eq!(
                listed
                    .iter()
                    .map(|r| (r.ordinal, r.raw_text.as_str()))
                    .collect::<Vec<_>>(),
                [(4, "Earlier"), (12, "Later")]
            );
            assert!(listed.iter().all(|r| r.citing_paper_id == CITING
                && r.matched_paper_id.is_none()
                && r.match_method == ReferenceMatchMethod::None));
        }
        assert_eq!(
            repo.list_for_paper(CITED).await?.remove(0).raw_text,
            "Other bibliography"
        );

        repo.replace_for_paper(CITING, Vec::new()).await?;
        assert!(repo.list_for_paper(CITING).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn failed_replacement_preserves_existing_entries() -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        repo.replace_for_paper(CITING, vec![entry(2, "Keep this")])
            .await?;
        let before = repo.list_for_paper(CITING).await?;
        assert!(matches!(
            repo.replace_for_paper(CITING, vec![entry(1, "First"), entry(1, "Duplicate")])
                .await,
            Err(StoreError::Conflict { .. })
        ));
        let invalid = NewReference {
            openalex_id: Some("w123".into()),
            ..entry(2, "Invalid ID")
        };
        assert!(matches!(
            repo.replace_for_paper(CITING, vec![entry(1, "First"), invalid])
                .await,
            Err(StoreError::Corrupt { .. })
        ));
        assert_eq!(repo.list_for_paper(CITING).await?, before);
        assert!(matches!(
            repo.replace_for_paper(PaperId::new(99), Vec::new()).await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn replacement_bounds_count_and_text_at_unicode_boundaries() -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        let batch = (0..2_000)
            .map(|ordinal| entry(ordinal, "Reference"))
            .collect();
        repo.replace_for_paper(CITING, batch).await?;
        let oversize = (0..2_001)
            .map(|ordinal| entry(ordinal, "Replacement"))
            .collect();
        assert!(matches!(
            repo.replace_for_paper(CITING, oversize).await,
            Err(StoreError::Corrupt { .. })
        ));
        let before = repo.list_for_paper(CITING).await?;
        assert_eq!(before.len(), 2_000);
        assert!(before.iter().all(|r| r.raw_text == "Reference"));

        let exact = "é".repeat(2_000);
        let oversized = format!("{exact}𐐀");
        let reference = NewReference {
            title_guess: Some(oversized.clone()),
            first_author_guess: Some(oversized.clone()),
            ..entry(1, &oversized)
        };
        repo.replace_for_paper(CITING, vec![reference]).await?;
        let stored = repo.list_for_paper(CITING).await?.remove(0);
        assert_eq!(stored.raw_text, exact);
        assert_eq!(stored.parsed_title.as_deref(), Some(exact.as_str()));
        assert_eq!(stored.parsed_first_author.as_deref(), Some(exact.as_str()));
        Ok(())
    }

    #[tokio::test]
    async fn only_valid_match_pairs_can_be_set_and_cleared() -> Result<(), StoreError> {
        let (_, repo) = setup().await?;
        repo.replace_for_paper(CITING, vec![entry(1, "Entry")])
            .await?;
        let id = repo.list_for_paper(CITING).await?.remove(0).id;
        repo.set_match(id, Some(CITED), Some(ReferenceMatchMethod::Doi))
            .await?;
        for (matched, method) in [
            (Some(CITED), None),
            (None, Some(ReferenceMatchMethod::Doi)),
            (Some(CITED), Some(ReferenceMatchMethod::None)),
            (None, Some(ReferenceMatchMethod::None)),
            (Some(CITING), Some(ReferenceMatchMethod::Title)),
        ] {
            assert!(matches!(
                repo.set_match(id, matched, method).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert!(matches!(
            repo.set_match(id, Some(PaperId::new(99)), Some(ReferenceMatchMethod::Doi))
                .await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        assert!(matches!(
            repo.set_match(ReferenceId::new(99), None, None).await,
            Err(StoreError::NotFound {
                entity: "reference"
            })
        ));
        let matched = repo.list_for_paper(CITING).await?.remove(0);
        assert_eq!(matched.match_method, ReferenceMatchMethod::Doi);
        assert_eq!(
            ReferenceSummary::from(matched),
            ReferenceSummary {
                id,
                raw_text: "Entry".into(),
                matched_paper_id: Some(CITED),
            }
        );

        repo.set_match(id, None, None).await?;
        let cleared = repo.list_for_paper(CITING).await?.remove(0);
        assert_eq!(cleared.matched_paper_id, None);
        assert_eq!(cleared.match_method, ReferenceMatchMethod::None);
        Ok(())
    }

    #[tokio::test]
    async fn identifier_lookup_matches_any_supplied_id_once()
    -> Result<(), Box<dyn std::error::Error>> {
        let (_, repo) = setup().await?;
        let doi = Doi::parse("https://doi.org/10.1234/EXAMPLE")?;
        let arxiv_id = ArxivId::parse("arXiv:1706.03762v3")?;
        repo.replace_for_paper(
            CITING,
            vec![
                NewReference {
                    doi: Some(doi.clone()),
                    arxiv_id: Some(arxiv_id.clone()),
                    openalex_id: Some("W123".into()),
                    title_guess: Some("Title".into()),
                    first_author_guess: Some("Author".into()),
                    year_guess: Some(1843),
                    source: ReferenceSource::Openalex,
                    ..entry(1, "All identifiers")
                },
                NewReference {
                    doi: Some(doi.clone()),
                    ..entry(2, "DOI only")
                },
                entry(3, "No identifiers"),
            ],
        )
        .await?;
        let stored = repo.list_for_paper(CITING).await?;
        let [all, doi_only, _] = stored.as_slice() else {
            panic!("expected three entries")
        };
        assert_eq!(all.source, ReferenceSource::Openalex);
        assert_eq!(all.parsed_title.as_deref(), Some("Title"));
        assert_eq!(all.parsed_first_author.as_deref(), Some("Author"));
        assert_eq!(all.parsed_year, Some(1843));
        assert_eq!(all.doi, Some(Doi::parse("10.1234/example")?));
        assert_eq!(all.arxiv_id, Some(ArxivId::parse("1706.03762")?));
        assert_eq!(all.openalex_id.as_deref(), Some("W123"));
        assert_eq!(
            repo.find_by_identifier(Some(&doi), None, None).await?,
            [all.id, doi_only.id]
        );
        assert_eq!(
            repo.find_by_identifier(None, Some(&arxiv_id), None).await?,
            [all.id]
        );
        assert_eq!(
            repo.find_by_identifier(None, None, Some("W123")).await?,
            [all.id]
        );
        assert_eq!(
            repo.find_by_identifier(Some(&doi), Some(&arxiv_id), Some("W123"))
                .await?,
            [all.id, doi_only.id]
        );
        assert!(
            repo.find_by_identifier(None, None, Some("W456"))
                .await?
                .is_empty()
        );
        assert!(repo.find_by_identifier(None, None, None).await?.is_empty());
        let too_long = format!("W{}", "1".repeat(2_048));
        assert!(matches!(
            repo.find_by_identifier(None, None, Some(&too_long)).await,
            Err(StoreError::Corrupt { .. })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_match_keeps_the_entry_eligible_for_rematching() -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        repo.replace_for_paper(
            CITING,
            vec![entry(3, "Later entry"), entry(1, "Matched entry")],
        )
        .await?;
        repo.replace_for_paper(OUTSIDE, vec![entry(1, "Outside the topic")])
            .await?;
        repo.replace_for_paper(CITED, vec![entry(2, "Cited paper's reference")])
            .await?;
        let id = repo.list_for_paper(CITING).await?.remove(0).id;
        repo.set_match(id, Some(CITED), Some(ReferenceMatchMethod::Title))
            .await?;
        let unmatched = repo.unmatched_in_topic(TOPIC).await?;
        assert_eq!(
            unmatched
                .iter()
                .map(|r| r.raw_text.as_str())
                .collect::<Vec<_>>(),
            ["Later entry", "Cited paper's reference"],
        );

        db.call(move |connection| {
            connection.execute("DELETE FROM paper WHERE id = ?1", [CITED.get()])?;
            let (matched, method): (Option<i64>, String) = connection.query_row(
                "SELECT matched_paper_id, match_method FROM reference WHERE id = ?1",
                [id.get()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            assert_eq!(matched, None);
            assert_eq!(method, "title");
            Ok(())
        })
        .await?;
        let unmatched = repo.unmatched_in_topic(TOPIC).await?;
        let [first, second] = unmatched.as_slice() else {
            panic!("expected two unmatched entries")
        };
        assert_eq!(first.id, id);
        assert_eq!(first.raw_text, "Matched entry");
        assert_eq!(first.matched_paper_id, None);
        assert_eq!(first.match_method, ReferenceMatchMethod::None);
        assert_eq!(second.ordinal, 3);
        assert!(repo.list_for_paper(CITED).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn reading_unnormalized_or_undecodable_values_reports_corruption()
    -> Result<(), StoreError> {
        let (db, repo) = setup().await?;
        for update in [
            "UPDATE reference SET doi = '10.1234/UPPERCASE'",
            "UPDATE reference SET arxiv_id = 'invalid'",
            "UPDATE reference SET openalex_id = 'https://openalex.org/W123'",
            "UPDATE reference SET parsed_year = 2147483648",
            "UPDATE reference SET matched_paper_id = citing_paper_id, match_method = 'title'",
            "UPDATE reference SET matched_paper_id = 2, match_method = 'none'",
        ] {
            repo.replace_for_paper(CITING, vec![entry(1, "Entry")])
                .await?;
            db.call(move |connection| {
                connection.execute(update, [])?;
                Ok(())
            })
            .await?;
            assert!(matches!(
                repo.list_for_paper(CITING).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        Ok(())
    }
}
