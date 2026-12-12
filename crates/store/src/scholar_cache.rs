//! Stores scholarly responses by provider and identifier for up to 30 days.

use rusqlite::{Row, TransactionBehavior, params};
use time::{OffsetDateTime, SignedDuration};

use crate::{
    db::{Db, StoreError},
    timestamp::{decode, encode},
};

const TTL: SignedDuration = SignedDuration::days(30);
const MAX_SOURCE_LEN: usize = 32;
const MAX_IDENTIFIER_CHARS: usize = 512;
const MAX_BODY_BYTES: usize = 5 * 1024 * 1024;

/// Reads and writes scholarly responses through a shared database handle.
#[derive(Debug, Clone)]
pub struct ScholarCacheRepo {
    db: Db,
}

impl ScholarCacheRepo {
    /// Creates a scholarly cache repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Returns the cached response for a key, if one is still fresh.
    ///
    /// Entries older than 30 days or with an unreadable timestamp are deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid key or stored body, or an
    /// error if the database operation fails.
    pub async fn get(&self, source: &str, identifier: &str) -> Result<Option<String>, StoreError> {
        self.get_at(source, identifier, OffsetDateTime::now_utc())
            .await
    }

    async fn get_at(
        &self,
        source: &str,
        identifier: &str,
        now: OffsetDateTime,
    ) -> Result<Option<String>, StoreError> {
        validate_key(source, identifier)?;
        let (source, identifier) = (source.to_owned(), identifier.to_owned());
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let key = params![source, identifier];
                let body = {
                    let mut statement = transaction.prepare(
                        "SELECT fetched_at, body FROM scholar_cache
                         WHERE source = ?1 AND identifier = ?2",
                    )?;
                    let mut rows = statement.query(key)?;
                    let Some(row) = rows.next()? else {
                        return Ok(None);
                    };
                    if is_expired(row, now)? {
                        None
                    } else {
                        let body =
                            row.get_ref("body")?
                                .as_str()
                                .map_err(|_| StoreError::Corrupt {
                                    what: "scholarly cache body is not UTF-8 text".to_owned(),
                                })?;
                        validate_body(body)?;
                        Some(body.to_owned())
                    }
                };
                if body.is_none() {
                    transaction.execute(
                        "DELETE FROM scholar_cache WHERE source = ?1 AND identifier = ?2",
                        key,
                    )?;
                }
                transaction.commit()?;
                Ok(body)
            })
            .await
    }

    /// Stores a response body and refreshes its fetch time on replacement.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid key, a body over 5 MiB, or
    /// an unrepresentable fetch time. Also returns errors from the database write.
    pub async fn put(
        &self,
        source: &str,
        identifier: &str,
        body: String,
    ) -> Result<(), StoreError> {
        self.put_at(source, identifier, body, OffsetDateTime::now_utc())
            .await
    }

    async fn put_at(
        &self,
        source: &str,
        identifier: &str,
        body: String,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        validate_key(source, identifier)?;
        validate_body(&body)?;
        let fetched_at = encode(now)?;
        let (source, identifier) = (source.to_owned(), identifier.to_owned());
        self.db
            .call(move |db| {
                db.execute(
                    "INSERT INTO scholar_cache (source, identifier, body, fetched_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT (source, identifier) DO UPDATE SET
                         body = excluded.body, fetched_at = excluded.fetched_at",
                    params![source, identifier, body, fetched_at],
                )?;
                Ok(())
            })
            .await
    }

    /// Deletes expired entries, including unreadable timestamps, and returns the count.
    ///
    /// # Errors
    ///
    /// Returns an error if the database operation fails.
    pub async fn purge_expired(&self) -> Result<usize, StoreError> {
        self.purge_expired_at(OffsetDateTime::now_utc()).await
    }

    async fn purge_expired_at(&self, now: OffsetDateTime) -> Result<usize, StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let expired_ids = {
                    let mut statement =
                        transaction.prepare("SELECT rowid, fetched_at FROM scholar_cache")?;
                    let mut rows = statement.query([])?;
                    let mut expired_ids = Vec::new();
                    while let Some(row) = rows.next()? {
                        if is_expired(row, now)? {
                            expired_ids.push(row.get::<_, i64>("rowid")?);
                        }
                    }
                    expired_ids
                };
                let deleted = {
                    let mut statement =
                        transaction.prepare("DELETE FROM scholar_cache WHERE rowid = ?1")?;
                    let mut deleted = 0;
                    for id in expired_ids {
                        deleted += statement.execute([id])?;
                    }
                    deleted
                };
                transaction.commit()?;
                Ok(deleted)
            })
            .await
    }
}

fn validate_key(source: &str, identifier: &str) -> Result<(), StoreError> {
    if source.is_empty() || source.len() > MAX_SOURCE_LEN || !source.is_ascii() {
        return Err(StoreError::Corrupt {
            what: "scholarly cache source must contain 1 to 32 ASCII characters".to_owned(),
        });
    }
    if identifier.is_empty() || identifier.chars().nth(MAX_IDENTIFIER_CHARS).is_some() {
        return Err(StoreError::Corrupt {
            what: "scholarly cache identifier must contain 1 to 512 characters".to_owned(),
        });
    }
    Ok(())
}

fn validate_body(body: &str) -> Result<(), StoreError> {
    if body.len() > MAX_BODY_BYTES {
        return Err(StoreError::Corrupt {
            what: "scholarly cache body exceeds 5 MiB".to_owned(),
        });
    }
    Ok(())
}

fn is_expired(row: &Row<'_>, now: OffsetDateTime) -> rusqlite::Result<bool> {
    let fetched_at = row
        .get_ref("fetched_at")?
        .as_str()
        .ok()
        .and_then(|text| decode(text).ok());
    let Some(fetched_at) = fetched_at else {
        tracing::debug!("discarding scholarly cache entry with an unreadable fetch time");
        return Ok(true);
    };
    Ok(now - fetched_at > TTL)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    #[tokio::test]
    async fn round_trips_bodies_by_source_and_identifier() -> Result<(), StoreError> {
        let repo = ScholarCacheRepo::new(Db::open_in_memory()?);
        let entries = [
            ("arxiv", "2410.12345", "<entry>Résumé</entry>"),
            ("arxiv", "2410.12346", "<entry>Another paper</entry>"),
            ("openalex", "2410.12345", "{\"title\":\"Résumé\"}"),
        ];
        for (source, identifier, body) in entries {
            repo.put(source, identifier, body.to_owned()).await?;
        }
        for (source, identifier, body) in entries {
            assert_eq!(repo.get(source, identifier).await?.as_deref(), Some(body));
        }
        assert_eq!(repo.get("openalex", "2410.12346").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn upsert_replaces_body_and_refreshes_fetched_at() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = ScholarCacheRepo::new(db.clone());
        repo.put_at("arxiv", "2410.12345", "original".to_owned(), NOW)
            .await?;
        repo.put_at(
            "arxiv",
            "2410.12345",
            "updated".to_owned(),
            NOW + SignedDuration::days(29),
        )
        .await?;

        assert_eq!(
            repo.get_at("arxiv", "2410.12345", NOW + SignedDuration::days(31))
                .await?
                .as_deref(),
            Some("updated")
        );
        let fetched_at: String = db
            .call(|db| {
                Ok(db.query_one("SELECT fetched_at FROM scholar_cache", [], |row| row.get(0))?)
            })
            .await?;
        assert_eq!(fetched_at, "1970-01-30T00:00:00.000000000Z");
        Ok(())
    }

    #[tokio::test]
    async fn get_deletes_only_when_older_than_thirty_days() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = ScholarCacheRepo::new(db.clone());
        repo.put_at("arxiv", "2410.12345", "response".to_owned(), NOW)
            .await?;

        for days in [29, 30] {
            assert_eq!(
                repo.get_at("arxiv", "2410.12345", NOW + SignedDuration::days(days))
                    .await?
                    .as_deref(),
                Some("response")
            );
        }
        let expired_at = NOW + SignedDuration::days(30) + SignedDuration::seconds(1);
        assert_eq!(repo.get_at("arxiv", "2410.12345", expired_at).await?, None);
        assert_eq!(row_count(&db).await?, 0);
        Ok(())
    }

    #[tokio::test]
    async fn get_deletes_entries_with_corrupt_timestamps() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = ScholarCacheRepo::new(db.clone());
        db.call(|db| {
            db.execute_batch(
                "INSERT INTO scholar_cache (source, identifier, body, fetched_at)
                 VALUES ('arxiv', 'invalid-date', 'response', 'yesterday'),
                        ('arxiv', 'invalid-utf8', 'response', CAST(X'FF' AS TEXT))",
            )?;
            Ok(())
        })
        .await?;

        assert_eq!(repo.get_at("arxiv", "invalid-date", NOW).await?, None);
        assert_eq!(repo.get_at("arxiv", "invalid-utf8", NOW).await?, None);
        assert_eq!(row_count(&db).await?, 0);
        Ok(())
    }

    #[tokio::test]
    async fn purge_counts_expired_and_corrupt_rows_and_keeps_fresh_rows() -> Result<(), StoreError>
    {
        let db = Db::open_in_memory()?;
        let repo = ScholarCacheRepo::new(db.clone());
        for (identifier, age) in [("expired", 31), ("boundary", 30), ("fresh", 29)] {
            repo.put_at(
                "arxiv",
                identifier,
                identifier.to_owned(),
                NOW - SignedDuration::days(age),
            )
            .await?;
        }
        db.call(|db| {
            db.execute(
                "INSERT INTO scholar_cache (source, identifier, body, fetched_at)
                 VALUES ('arxiv', 'corrupt', 'response', 'tomorrow')",
                [],
            )?;
            Ok(())
        })
        .await?;

        assert_eq!(repo.purge_expired_at(NOW).await?, 2);
        assert_eq!(row_count(&db).await?, 2);
        assert_eq!(repo.purge_expired_at(NOW).await?, 0);
        for identifier in ["boundary", "fresh"] {
            assert_eq!(
                repo.get_at("arxiv", identifier, NOW).await?.as_deref(),
                Some(identifier)
            );
        }
        assert_eq!(repo.purge_expired().await?, 2);
        Ok(())
    }

    #[tokio::test]
    async fn rejects_invalid_sources_and_identifiers_without_writing() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let repo = ScholarCacheRepo::new(db.clone());
        for (source, identifier) in [
            ("", "valid"),
            ("árxiv", "valid"),
            (&"a".repeat(33), "valid"),
            ("arxiv", ""),
            ("arxiv", &"é".repeat(513)),
        ] {
            assert!(matches!(
                repo.get(source, identifier).await,
                Err(StoreError::Corrupt { .. })
            ));
            assert!(matches!(
                repo.put(source, identifier, "response".to_owned()).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert_eq!(row_count(&db).await?, 0);

        let source = "a".repeat(32);
        let identifier = "é".repeat(512);
        repo.put_at(&source, &identifier, "response".to_owned(), NOW)
            .await?;
        assert_eq!(
            repo.get_at(&source, &identifier, NOW).await?.as_deref(),
            Some("response")
        );
        Ok(())
    }

    #[tokio::test]
    async fn rejects_bodies_over_five_mib_without_replacing_the_entry() -> Result<(), StoreError> {
        let repo = ScholarCacheRepo::new(Db::open_in_memory()?);
        let limit = 5 * 1024 * 1024;
        let body = "é".repeat(limit / 2);
        repo.put_at("arxiv", "2410.12345", body, NOW).await?;
        let oversized_body = "é".repeat(limit / 2 + 1);
        assert!(matches!(
            repo.put("arxiv", "2410.12345", oversized_body).await,
            Err(StoreError::Corrupt { .. })
        ));
        assert_eq!(
            repo.get_at("arxiv", "2410.12345", NOW)
                .await?
                .as_ref()
                .map(String::len),
            Some(limit)
        );
        Ok(())
    }

    async fn row_count(db: &Db) -> Result<i64, StoreError> {
        db.call(|db| Ok(db.query_one("SELECT count(*) FROM scholar_cache", [], |row| row.get(0))?))
            .await
    }
}
