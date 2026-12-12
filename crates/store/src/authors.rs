//! Author storage with normalized names and ordered paper-author links.

use std::collections::BTreeMap;

use domain::ids::{AuthorId, PaperId};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::db::{Db, StoreError};

const MAX_AUTHORS_PER_PAPER: usize = 500;

/// Normalizes an author name for matching and filtering.
///
/// Applies Unicode NFKD, removes combining marks, lowercases, and joins words with single spaces.
/// Also folds `ø` to `o`, `ł` to `l`, `đ` to `d`, `ß` to `ss`, `æ` to `ae`, and `œ` to `oe`.
#[must_use]
pub fn normalize_name(name: &str) -> String {
    let decomposed: String = name.nfkd().filter(|&ch| !is_combining_mark(ch)).collect();
    let lowercase = decomposed.to_lowercase();
    let mut normalized = String::with_capacity(lowercase.len());
    for word in lowercase.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        for ch in word.chars() {
            match ch {
                'ø' => normalized.push('o'),
                'ł' => normalized.push('l'),
                'đ' => normalized.push('d'),
                'ß' => normalized.push_str("ss"),
                'æ' => normalized.push_str("ae"),
                'œ' => normalized.push_str("oe"),
                _ => normalized.push(ch),
            }
        }
    }
    normalized
}

/// Stores authors and reads paper-author links through a shared database handle.
#[derive(Debug, Clone)]
pub struct AuthorRepo {
    db: Db,
}

impl AuthorRepo {
    /// Creates an author repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Replaces a paper's author list in publication order.
    ///
    /// Processes the first 500 entries and skips names that normalize to an empty string.
    /// A matching author row keeps its original display name. If several rows match, the one
    /// with the lowest ID is reused. Repeated names can occupy distinct positions on a paper.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for a missing paper, or an error if the database write fails.
    pub async fn set_paper_authors(
        &self,
        paper: PaperId,
        names: &[String],
    ) -> Result<(), StoreError> {
        let names: Vec<_> = names.iter().take(MAX_AUTHORS_PER_PAPER).cloned().collect();
        self.db
            .call(move |db| {
                // The name index is non-unique. Acquire the write lock before looking up authors
                // so concurrent writers cannot both decide to insert the same name.
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let exists: bool = transaction.query_row(
                    "SELECT EXISTS (SELECT 1 FROM paper WHERE id = ?1)",
                    [paper.get()],
                    |row| row.get(0),
                )?;
                if !exists {
                    return Err(StoreError::NotFound { entity: "paper" });
                }
                transaction.execute("DELETE FROM paper_author WHERE paper_id = ?1", [paper.get()])?;

                {
                    let mut find = transaction.prepare(
                        "SELECT id FROM author WHERE normalized_name = ?1 ORDER BY id LIMIT 1",
                    )?;
                    let mut insert = transaction.prepare(
                        "INSERT INTO author (display_name, normalized_name) VALUES (?1, ?2)",
                    )?;
                    let mut link = transaction.prepare(
                        "INSERT INTO paper_author (paper_id, author_id, position) VALUES (?1, ?2, ?3)",
                    )?;
                    let valid_names = names.iter().filter_map(|name| {
                        let normalized = normalize_name(name);
                        (!normalized.is_empty()).then_some((name, normalized))
                    });
                    for (position, (name, normalized)) in (0_i64..).zip(valid_names) {
                        let existing = find
                            .query_row([&normalized], |row| row.get(0).map(AuthorId::new))
                            .optional()?;
                        let author = match existing {
                            Some(id) => id,
                            None => AuthorId::new(insert.insert(params![name, normalized])?),
                        };
                        link.execute(params![paper.get(), author.get(), position])?;
                    }
                }
                transaction.commit()?;
                Ok(())
            })
            .await
    }

    /// Returns display names in publication order, or an empty list when there are no links.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails.
    pub async fn authors_of(&self, paper: PaperId) -> Result<Vec<String>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT a.display_name FROM paper_author AS pa
                     JOIN author AS a ON a.id = pa.author_id
                     WHERE pa.paper_id = ?1 ORDER BY pa.position",
                )?;
                let authors = statement.query_map([paper.get()], |row| row.get(0))?;
                Ok(authors.collect::<Result<_, _>>()?)
            })
            .await
    }

    /// Fetches display names in publication order for many papers in one query.
    ///
    /// The map contains entries for papers with author links.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails.
    pub async fn authors_of_many(
        &self,
        papers: &[PaperId],
    ) -> Result<BTreeMap<PaperId, Vec<String>>, StoreError> {
        if papers.is_empty() {
            return Ok(BTreeMap::new());
        }
        // Bind one JSON array of integer IDs to avoid SQLite's limit on parameter count.
        let ids = papers.iter().map(ToString::to_string).collect::<Vec<_>>();
        let ids = format!("[{}]", ids.join(","));
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT pa.paper_id, a.display_name FROM paper_author AS pa
                     JOIN author AS a ON a.id = pa.author_id
                     WHERE pa.paper_id IN (SELECT value FROM json_each(?1))
                     ORDER BY pa.paper_id, pa.position",
                )?;
                let rows = statement.query_map([ids], |row| {
                    Ok((PaperId::new(row.get(0)?), row.get::<_, String>(1)?))
                })?;
                let mut authors = BTreeMap::<_, Vec<_>>::new();
                for row in rows {
                    let (paper, name) = row?;
                    authors.entry(paper).or_default().push(name);
                }
                Ok(authors)
            })
            .await
    }

    /// Returns distinct paper IDs for a literal author-name prefix, in ID order.
    ///
    /// The query is normalized with [`normalize_name`]. An empty normalized query has no matches.
    ///
    /// # Errors
    ///
    /// Returns an error if the database read fails.
    pub async fn papers_by_author(&self, query: &str) -> Result<Vec<PaperId>, StoreError> {
        let query = normalize_name(query);
        if query.is_empty() {
            return Ok(Vec::new());
        }
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT DISTINCT pa.paper_id FROM author AS a
                     JOIN paper_author AS pa ON pa.author_id = a.id
                     WHERE instr(a.normalized_name, ?1) = 1 ORDER BY pa.paper_id",
                )?;
                let papers = statement.query_map([query], |row| row.get(0).map(PaperId::new))?;
                Ok(papers.collect::<Result<_, _>>()?)
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;
    use crate::timestamp;

    async fn insert_paper(db: &Db) -> Result<PaperId, StoreError> {
        let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
        db.call(move |db| {
            let mut statement = db.prepare(
                "INSERT INTO paper (title, status, metadata_source, created_at, updated_at)
                 VALUES ('Test paper', 'metadata_only', 'user', ?1, ?1)",
            )?;
            Ok(PaperId::new(statement.insert([at])?))
        })
        .await
    }

    #[test]
    fn normalizes_unicode_author_names() {
        for (name, expected) in [
            ("Ashish Vaswani", "ashish vaswani"),
            ("José  Núñez", "jose nunez"),
            ("Łukasz Kaiser", "lukasz kaiser"),
            ("Søren Kierkegaard", "soren kierkegaard"),
            ("ＡＢＣ", "abc"),
            ("\u{2003}Đ Æ\tŒ ẞ\n", "d ae oe ss"),
            ("Jose\u{301} Nu\u{301}n\u{303}ez", "jose nunez"),
            ("ΟΣ", "ος"),
            ("\u{2003}\r\n", ""),
        ] {
            assert_eq!(normalize_name(name), expected, "{name:?}");
        }
    }

    #[tokio::test]
    async fn preserves_display_names_and_contiguous_positions_when_skipping_blanks()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let paper = insert_paper(&db).await?;
        repo.set_paper_authors(
            paper,
            &["".into(), " Zoë ".into(), "\t\u{2003}".into(), "Ada".into()],
        )
        .await?;

        assert_eq!(repo.authors_of(paper).await?, [" Zoë ", "Ada"]);
        db.call(move |db| {
            let mut statement = db.prepare(
                "SELECT position FROM paper_author WHERE paper_id = ?1 ORDER BY position",
            )?;
            let positions = statement.query_map([paper.get()], |row| row.get::<_, i64>(0))?;
            assert_eq!(positions.collect::<Result<Vec<_>, _>>()?, [0, 1]);
            Ok(())
        })
        .await
    }

    #[tokio::test]
    async fn replacement_removes_previous_links_and_an_empty_list_clears_the_paper()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let paper = insert_paper(&db).await?;
        repo.set_paper_authors(paper, &["Old first".into(), "Old second".into()])
            .await?;

        repo.set_paper_authors(paper, &["New author".into()])
            .await?;
        assert_eq!(repo.authors_of(paper).await?, ["New author"]);
        assert!(repo.papers_by_author("old").await?.is_empty());

        repo.set_paper_authors(paper, &[]).await?;
        assert!(repo.authors_of(paper).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn batch_read_reuses_shared_authors_and_preserves_each_papers_order()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let first = insert_paper(&db).await?;
        let second = insert_paper(&db).await?;
        let empty = insert_paper(&db).await?;
        let unrequested = insert_paper(&db).await?;

        repo.set_paper_authors(first, &["First".into(), "José Núñez".into()])
            .await?;
        repo.set_paper_authors(second, &["JOSE  NUNEZ".into(), "Second".into()])
            .await?;
        repo.set_paper_authors(unrequested, &["José Núñez".into()])
            .await?;

        let authors = repo.authors_of_many(&[second, first, empty, first]).await?;
        assert_eq!(
            authors,
            BTreeMap::from([
                (first, vec!["First".into(), "José Núñez".into()]),
                (second, vec!["José Núñez".into(), "Second".into()]),
            ])
        );
        assert!(repo.authors_of_many(&[]).await?.is_empty());
        db.call(|db| {
            let count: i64 = db.query_row(
                "SELECT COUNT(*) FROM author WHERE normalized_name = 'jose nunez'",
                [],
                |row| row.get(0),
            )?;
            assert_eq!(count, 1);
            Ok(())
        })
        .await
    }

    #[tokio::test]
    async fn caps_the_number_of_input_entries() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let paper = insert_paper(&db).await?;
        let names: Vec<_> = (0..MAX_AUTHORS_PER_PAPER + 2)
            .map(|index| format!("Author {index}"))
            .collect();

        repo.set_paper_authors(paper, &names).await?;

        let stored = repo.authors_of(paper).await?;
        assert_eq!(stored.len(), MAX_AUTHORS_PER_PAPER);
        assert!(stored.iter().eq(names.iter().take(MAX_AUTHORS_PER_PAPER)));
        Ok(())
    }

    #[tokio::test]
    async fn author_filter_matches_literal_prefixes_and_returns_each_paper_once()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let first = insert_paper(&db).await?;
        let second = insert_paper(&db).await?;
        let other = insert_paper(&db).await?;
        repo.set_paper_authors(first, &["Zoë_One".into(), "zoe_ONE".into()])
            .await?;
        repo.set_paper_authors(second, &["Zoë_Two".into()]).await?;
        repo.set_paper_authors(other, &["Zoe X".into()]).await?;

        assert_eq!(repo.authors_of(first).await?, ["Zoë_One", "Zoë_One"]);
        assert_eq!(repo.papers_by_author(" ZOË_ ").await?, [first, second]);
        assert_eq!(repo.papers_by_author("zoe_one").await?, [first]);
        assert!(repo.papers_by_author("one").await?.is_empty());
        assert!(repo.papers_by_author(" ").await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn replacing_authors_of_a_missing_paper_returns_not_found() -> Result<(), StoreError> {
        let repo = AuthorRepo::new(Db::open_in_memory()?);
        assert!(matches!(
            repo.set_paper_authors(PaperId::new(1), &[]).await,
            Err(StoreError::NotFound { entity: "paper" })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn failed_replacement_rolls_back_new_authors_and_restores_previous_links()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = AuthorRepo::new(db.clone());
        let paper = insert_paper(&db).await?;
        repo.set_paper_authors(paper, &["Original".into()]).await?;
        db.call(|db| {
            db.execute_batch(
                "CREATE TRIGGER reject_second_author BEFORE INSERT ON paper_author
                 WHEN NEW.position = 1 BEGIN SELECT RAISE(ABORT, 'test link failure'); END;",
            )?;
            Ok(())
        })
        .await?;

        let result = repo
            .set_paper_authors(paper, &["Replace".into(), "Trigger".into()])
            .await;

        assert!(matches!(result, Err(StoreError::Sqlite(_))));
        assert_eq!(repo.authors_of(paper).await?, ["Original"]);
        db.call(|db| {
            let count: i64 = db.query_row("SELECT COUNT(*) FROM author", [], |row| row.get(0))?;
            assert_eq!(count, 1);
            Ok(())
        })
        .await
    }
}
