//! Persists topics and their paper memberships.

use domain::{
    dto::{TopicRef, TopicSummary},
    ids::{PaperId, TopicId},
    values::{TopicDescription, TopicName},
};
use rusqlite::{Connection, Row, TransactionBehavior, params, types::FromSql};
use time::OffsetDateTime;

use crate::{
    db::{Db, StoreError},
    timestamp,
};

/// A topic's summary and editable settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TopicDetails {
    /// The topic's display name, description, paper count, and last update.
    pub summary: TopicSummary,
    /// The optional description.
    pub description: Option<TopicDescription>,
    /// The minimum score for similarity connections, between zero and one.
    pub similarity_threshold: f64,
    /// When the topic was created.
    pub created_at: OffsetDateTime,
}

/// Reads and writes topics and memberships through a shared database handle.
#[derive(Debug, Clone)]
pub struct TopicRepo {
    db: Db,
}

impl TopicRepo {
    /// Creates a topic repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Creates a topic with the default similarity threshold.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Conflict`] if the normalized name is already in use,
    /// or an error if the timestamp cannot be stored or the insert fails.
    pub async fn create(
        &self,
        name: TopicName,
        description: Option<TopicDescription>,
    ) -> Result<TopicId, StoreError> {
        self.db
            .call(move |db| {
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                let id = db
                    .prepare(
                        "INSERT INTO topic (name, name_key, description, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?4)",
                    )?
                    .insert(params![
                        name.as_str(),
                        name.normalized_key(),
                        description.as_ref().map(TopicDescription::as_str),
                        now,
                    ])?;
                Ok(TopicId::new(id))
            })
            .await
    }

    /// Changes the display name and its normalized uniqueness key.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic, [`StoreError::Conflict`]
    /// if another topic uses the normalized name, or an error if the update fails.
    pub async fn rename(&self, id: TopicId, name: TopicName) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                require_topic_change(db.execute(
                    "UPDATE topic SET name = ?1, name_key = ?2, updated_at = ?3 WHERE id = ?4",
                    params![name.as_str(), name.normalized_key(), now, id.get()],
                )?)
            })
            .await
    }

    /// Replaces the description, or clears it when given `None`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic or an error if the update fails.
    pub async fn set_description(
        &self,
        id: TopicId,
        description: Option<TopicDescription>,
    ) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                require_topic_change(db.execute(
                    "UPDATE topic SET description = ?1, updated_at = ?2 WHERE id = ?3",
                    params![
                        description.as_ref().map(TopicDescription::as_str),
                        now,
                        id.get(),
                    ],
                )?)
            })
            .await
    }

    /// Changes the similarity threshold to a value within `0.0..=1.0`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid threshold, [`StoreError::NotFound`]
    /// for an unknown topic, or an error if the update fails.
    pub async fn set_similarity_threshold(
        &self,
        id: TopicId,
        threshold: f64,
    ) -> Result<(), StoreError> {
        let threshold = valid_threshold(threshold)?;
        self.db
            .call(move |db| {
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                require_topic_change(db.execute(
                    "UPDATE topic SET similarity_threshold = ?1, updated_at = ?2 WHERE id = ?3",
                    params![threshold, now, id.get()],
                )?)
            })
            .await
    }

    /// Deletes the topic and its memberships, connections, overrides, layout, conversations,
    /// and notes. Papers remain in the workspace library even when their last topic is deleted.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic or an error if the delete fails.
    pub async fn delete(&self, id: TopicId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                require_topic_change(db.execute("DELETE FROM topic WHERE id = ?1", [id.get()])?)
            })
            .await
    }

    /// Adds a paper to a topic. An existing membership retains its original addition time.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic or paper,
    /// or an error if the insert fails.
    pub async fn add_paper(&self, topic: TopicId, paper: PaperId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                require_membership_parents(&transaction, topic, paper)?;
                let now = timestamp::encode(OffsetDateTime::now_utc())?;
                transaction.execute(
                    "INSERT INTO topic_paper (topic_id, paper_id, added_at)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT (topic_id, paper_id) DO NOTHING",
                    params![topic.get(), paper.get(), now],
                )?;
                Ok(transaction.commit()?)
            })
            .await
    }

    /// Removes a paper's membership and its connections in the topic.
    /// If both entities exist and the membership is already absent, this succeeds.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic or paper,
    /// or an error if the delete fails.
    pub async fn remove_paper(&self, topic: TopicId, paper: PaperId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let transaction = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                require_membership_parents(&transaction, topic, paper)?;
                transaction.execute(
                    "DELETE FROM topic_paper WHERE topic_id = ?1 AND paper_id = ?2",
                    params![topic.get(), paper.get()],
                )?;
                Ok(transaction.commit()?)
            })
            .await
    }

    /// Lists a topic's papers by addition time, breaking ties by paper ID.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic or an error if the read fails.
    pub async fn papers_in(&self, topic: TopicId) -> Result<Vec<PaperId>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT topic_paper.paper_id
                     FROM topic LEFT JOIN topic_paper ON topic_paper.topic_id = topic.id
                     WHERE topic.id = ?1
                     ORDER BY topic_paper.added_at, topic_paper.paper_id",
                )?;
                let mut rows = statement
                    .query_and_then([topic.get()], |row| {
                        Ok(read_column::<Option<i64>>(row, "paper_id")?.map(PaperId::new))
                    })?
                    .peekable();
                if rows.peek().is_none() {
                    return Err(StoreError::NotFound { entity: "topic" });
                }
                rows.filter_map(Result::transpose).collect()
            })
            .await
    }

    /// Lists the topics containing a paper, ordered by normalized topic name.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown paper, [`StoreError::Corrupt`]
    /// for an invalid stored value, or an error if the read fails.
    pub async fn topics_of(&self, paper: PaperId) -> Result<Vec<TopicRef>, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT topic.id, topic.name
                     FROM paper
                     LEFT JOIN topic_paper ON topic_paper.paper_id = paper.id
                     LEFT JOIN topic ON topic.id = topic_paper.topic_id
                     WHERE paper.id = ?1
                     ORDER BY topic.name_key",
                )?;
                let mut rows = statement
                    .query_and_then([paper.get()], |row| {
                        read_column::<Option<i64>>(row, "id")?
                            .map(|id| {
                                Ok(TopicRef {
                                    id: TopicId::new(id),
                                    name: read_topic_name(row)?,
                                })
                            })
                            .transpose()
                    })?
                    .peekable();
                if rows.peek().is_none() {
                    return Err(StoreError::NotFound { entity: "paper" });
                }
                rows.filter_map(Result::transpose).collect()
            })
            .await
    }

    /// Lists all topics with current paper counts in normalized name order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Corrupt`] for an invalid stored value or an error if the read fails.
    pub async fn list(&self) -> Result<Vec<TopicSummary>, StoreError> {
        self.db
            .call(|db| {
                let mut statement = db.prepare(
                    "SELECT id, name, updated_at, description,
                            (SELECT COUNT(*) FROM topic_paper WHERE topic_id = topic.id) AS paper_count
                     FROM topic ORDER BY name_key",
                )?;
                statement
                    .query_and_then([], |row| {
                        read_summary(row, read_description(row)?.map(String::from))
                    })?
                    .collect()
            })
            .await
    }

    /// Returns a topic's details and current paper count.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::NotFound`] for an unknown topic, [`StoreError::Corrupt`] for
    /// an invalid stored value, or an error if the read fails.
    pub async fn get(&self, id: TopicId) -> Result<TopicDetails, StoreError> {
        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "SELECT id, name, updated_at, description, similarity_threshold, created_at,
                            (SELECT COUNT(*) FROM topic_paper WHERE topic_id = topic.id) AS paper_count
                     FROM topic WHERE id = ?1",
                )?;
                let mut rows = statement.query([id.get()])?;
                let row = rows.next()?.ok_or(StoreError::NotFound { entity: "topic" })?;
                let description = read_description(row)?;
                let display_description = description
                    .as_ref()
                    .map(|description| description.as_str().to_owned());
                Ok(TopicDetails {
                    summary: read_summary(row, display_description)?,
                    description,
                    similarity_threshold: valid_threshold(read_column(row, "similarity_threshold")?)?,
                    created_at: timestamp::decode(&read_column::<String>(row, "created_at")?)?,
                })
            })
            .await
    }
}

fn require_topic_change(changed: usize) -> Result<(), StoreError> {
    if changed == 0 {
        return Err(StoreError::NotFound { entity: "topic" });
    }
    Ok(())
}

fn require_membership_parents(
    db: &Connection,
    topic: TopicId,
    paper: PaperId,
) -> Result<(), StoreError> {
    let (topic_exists, paper_exists) = db.query_one(
        "SELECT EXISTS (SELECT 1 FROM topic WHERE id = ?1),
                EXISTS (SELECT 1 FROM paper WHERE id = ?2)",
        params![topic.get(), paper.get()],
        |row| Ok((row.get::<_, bool>(0)?, row.get::<_, bool>(1)?)),
    )?;
    if !topic_exists {
        return Err(StoreError::NotFound { entity: "topic" });
    }
    if !paper_exists {
        return Err(StoreError::NotFound { entity: "paper" });
    }
    Ok(())
}

fn valid_threshold(threshold: f64) -> Result<f64, StoreError> {
    if (0.0..=1.0).contains(&threshold) {
        Ok(threshold)
    } else {
        Err(StoreError::Corrupt {
            what: "topic similarity threshold must be between 0 and 1".to_owned(),
        })
    }
}

fn read_column<T: FromSql>(row: &Row<'_>, column: &str) -> Result<T, StoreError> {
    row.get(column).map_err(|error| StoreError::Corrupt {
        what: format!("cannot decode topic query column {column}: {error}"),
    })
}

fn read_topic_name(row: &Row<'_>) -> Result<TopicName, StoreError> {
    TopicName::new(&read_column::<String>(row, "name")?).map_err(|error| StoreError::Corrupt {
        what: error.to_string(),
    })
}

fn read_description(row: &Row<'_>) -> Result<Option<TopicDescription>, StoreError> {
    read_column::<Option<String>>(row, "description")?
        .as_deref()
        .map(TopicDescription::new)
        .transpose()
        .map_err(|error| StoreError::Corrupt {
            what: error.to_string(),
        })
}

fn read_summary(row: &Row<'_>, description: Option<String>) -> Result<TopicSummary, StoreError> {
    let paper_count = u64::try_from(read_column::<i64>(row, "paper_count")?).map_err(|_| {
        StoreError::Corrupt {
            what: "topic paper count is negative".to_owned(),
        }
    })?;
    Ok(TopicSummary {
        id: TopicId::new(read_column(row, "id")?),
        name: read_topic_name(row)?,
        paper_count,
        updated_at: timestamp::decode(&read_column::<String>(row, "updated_at")?)?,
        description,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    async fn insert_paper(db: &Db) -> Result<PaperId, StoreError> {
        db.call(|db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            let id = db
                .prepare(
                    "INSERT INTO paper (title, status, metadata_source, created_at, updated_at)
                     VALUES ('A paper', 'metadata_only', 'user', ?1, ?1)",
                )?
                .insert([at])?;
            Ok(PaperId::new(id))
        })
        .await
    }

    async fn reset_updated_at(db: &Db, id: TopicId) -> Result<(), StoreError> {
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "UPDATE topic SET updated_at = ?1 WHERE id = ?2",
                params![at, id.get()],
            )?;
            Ok(())
        })
        .await
    }

    #[tokio::test]
    async fn creates_and_lists_topics_in_normalized_name_order() -> TestResult {
        let repo = TopicRepo::new(Db::open_in_memory()?);
        assert!(repo.list().await?.is_empty());
        let zebra = repo.create(TopicName::new("Zebras")?, None).await?;
        let name = TopicName::new("  aquatic biology  ")?;
        let description = TopicDescription::new("  Research notes  ")?;
        let aquatic = repo.create(name.clone(), Some(description.clone())).await?;

        let details = repo.get(aquatic).await?;
        assert_eq!(details.summary.name, name);
        assert_eq!(details.description, Some(description));
        assert_eq!(details.similarity_threshold, 0.55);
        assert_eq!(details.summary.updated_at, details.created_at);
        assert_eq!(details.summary.paper_count, 0);
        let topics = repo.list().await?;
        let descriptions: Vec<_> = topics
            .iter()
            .map(|topic| topic.description.as_deref())
            .collect();
        assert_eq!(descriptions, vec![Some("  Research notes  "), None]);
        assert_eq!(
            topics,
            vec![details.summary, repo.get(zebra).await?.summary]
        );
        assert!(repo.papers_in(aquatic).await?.is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn normalized_name_conflicts_leave_existing_topics_intact() -> TestResult {
        let repo = TopicRepo::new(Db::open_in_memory()?);
        let first = repo.create(TopicName::new("Écology")?, None).await?;
        let second = repo.create(TopicName::new("Physics")?, None).await?;

        assert!(matches!(
            repo.create(TopicName::new("  ÉCOLOGY\u{2003}")?, None)
                .await,
            Err(StoreError::Conflict { .. })
        ));
        let before = repo.get(second).await?;
        assert!(matches!(
            repo.rename(second, TopicName::new("éCOLOGY ")?).await,
            Err(StoreError::Conflict { .. })
        ));
        assert_eq!(repo.get(second).await?, before);

        let new_name = TopicName::new("CHEMISTRY")?;
        repo.rename(second, new_name.clone()).await?;
        assert_eq!(repo.get(second).await?.summary.name, new_name);
        repo.create(TopicName::new("physics")?, None).await?;
        repo.rename(first, TopicName::new("ÉCOLOGY")?).await?;
        Ok(())
    }

    #[tokio::test]
    async fn edits_refresh_updated_at_and_validate_threshold_bounds() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let id = repo.create(TopicName::new("Ecology")?, None).await?;
        let created_at = repo.get(id).await?.created_at;

        reset_updated_at(&db, id).await?;
        repo.rename(id, TopicName::new("Biology")?).await?;
        assert!(repo.get(id).await?.summary.updated_at > OffsetDateTime::UNIX_EPOCH);

        reset_updated_at(&db, id).await?;
        let description = TopicDescription::new("Lab notes")?;
        repo.set_description(id, Some(description.clone())).await?;
        let details = repo.get(id).await?;
        assert_eq!(details.description, Some(description));
        assert!(details.summary.updated_at > OffsetDateTime::UNIX_EPOCH);
        repo.set_description(id, None).await?;
        assert_eq!(repo.get(id).await?.description, None);

        for threshold in [0.0, 1.0] {
            reset_updated_at(&db, id).await?;
            repo.set_similarity_threshold(id, threshold).await?;
            let details = repo.get(id).await?;
            assert_eq!(details.similarity_threshold, threshold);
            assert!(details.summary.updated_at > OffsetDateTime::UNIX_EPOCH);
            assert_eq!(details.created_at, created_at);
        }
        let before = repo.get(id).await?;
        for threshold in [-0.01, 1.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                repo.set_similarity_threshold(id, threshold).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert_eq!(repo.get(id).await?, before);
        Ok(())
    }

    #[tokio::test]
    async fn membership_is_idempotent_ordered_and_counted_per_topic() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let zebra = repo.create(TopicName::new("Zebras")?, None).await?;
        let aquatic = repo
            .create(TopicName::new("aquatic biology")?, None)
            .await?;
        let second = insert_paper(&db).await?;
        let first = insert_paper(&db).await?;
        assert!(repo.topics_of(first).await?.is_empty());

        repo.add_paper(zebra, first).await?;
        db.call(move |db| {
            let early = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "UPDATE topic_paper SET added_at = ?1 WHERE topic_id = ?2 AND paper_id = ?3",
                params![early, zebra.get(), first.get()],
            )?;
            Ok(())
        })
        .await?;
        repo.add_paper(zebra, second).await?;
        repo.add_paper(zebra, first).await?;
        repo.add_paper(aquatic, first).await?;

        assert_eq!(repo.papers_in(zebra).await?, vec![first, second]);
        assert_eq!(
            repo.topics_of(first).await?,
            vec![
                TopicRef {
                    id: aquatic,
                    name: TopicName::new("aquatic biology")?
                },
                TopicRef {
                    id: zebra,
                    name: TopicName::new("Zebras")?
                },
            ]
        );
        let counts: Vec<_> = repo
            .list()
            .await?
            .into_iter()
            .map(|topic| topic.paper_count)
            .collect();
        assert_eq!(counts, vec![1, 2]);

        repo.remove_paper(zebra, first).await?;
        repo.remove_paper(zebra, first).await?;
        assert_eq!(repo.papers_in(zebra).await?, vec![second]);
        assert_eq!(repo.papers_in(aquatic).await?, vec![first]);
        assert_eq!(repo.get(zebra).await?.summary.paper_count, 1);
        Ok(())
    }

    #[tokio::test]
    async fn membership_removal_cascades_only_connections_in_that_topic() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let removed = repo.create(TopicName::new("Ecology")?, None).await?;
        let other = repo.create(TopicName::new("Physics")?, None).await?;
        let first = insert_paper(&db).await?;
        let second = insert_paper(&db).await?;
        for topic in [removed, other] {
            repo.add_paper(topic, first).await?;
            repo.add_paper(topic, second).await?;
        }
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "INSERT INTO connection (topic_id, kind, paper_a, paper_b, directed, label, origin, created_at)
                 VALUES (?1, 'manual', ?3, ?4, 0, 'Related', 'manual', ?5),
                        (?2, 'manual', ?3, ?4, 0, 'Related', 'manual', ?5)",
                params![removed.get(), other.get(), first.get(), second.get(), at],
            )?;
            db.execute(
                "INSERT INTO connection_override (topic_id, kind, paper_a, paper_b, action)
                 VALUES (?1, 'cites', ?2, ?3, 'hidden')",
                params![removed.get(), first.get(), second.get()],
            )?;
            Ok(())
        })
        .await?;

        repo.remove_paper(removed, second).await?;
        db.call(move |db| {
            let remaining_connection: i64 =
                db.query_one("SELECT topic_id FROM connection", [], |row| row.get(0))?;
            let remaining_override: i64 =
                db.query_one("SELECT topic_id FROM connection_override", [], |row| {
                    row.get(0)
                })?;
            assert_eq!(remaining_connection, other.get());
            assert_eq!(remaining_override, removed.get());
            Ok(())
        })
        .await?;
        Ok(())
    }

    #[tokio::test]
    async fn deleting_a_topic_cascades_its_rows_and_keeps_orphaned_papers() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let deleted = repo.create(TopicName::new("Ecology")?, None).await?;
        let remaining = repo.create(TopicName::new("Physics")?, None).await?;
        let orphaned = insert_paper(&db).await?;
        let shared = insert_paper(&db).await?;
        repo.add_paper(deleted, orphaned).await?;
        repo.add_paper(deleted, shared).await?;
        repo.add_paper(remaining, shared).await?;
        db.call(move |db| {
            let at = timestamp::encode(OffsetDateTime::UNIX_EPOCH)?;
            db.execute(
                "INSERT INTO connection (topic_id, kind, paper_a, paper_b, directed, label, origin, created_at)
                 VALUES (?1, 'manual', ?2, ?3, 0, 'Related', 'manual', ?4)",
                params![deleted.get(), orphaned.get(), shared.get(), at],
            )?;
            db.execute(
                "INSERT INTO connection_override (topic_id, kind, paper_a, paper_b, action)
                 VALUES (?1, 'cites', ?2, ?3, 'removed')",
                params![deleted.get(), orphaned.get(), shared.get()],
            )?;
            db.execute(
                "INSERT INTO graph_layout (topic_id, paper_id, x, y) VALUES (?1, ?2, 0, 0)",
                params![deleted.get(), orphaned.get()],
            )?;
            db.execute(
                "INSERT INTO conversation (topic_id, title, created_at) VALUES (?1, 'Discussion', ?2)",
                params![deleted.get(), at],
            )?;
            db.execute(
                "INSERT INTO note (topic_id, kind, title, created_at, updated_at)
                 VALUES (?1, 'freeform', 'Notes', ?2, ?2)",
                params![deleted.get(), at],
            )?;
            Ok(())
        })
        .await?;

        repo.delete(deleted).await?;
        assert!(matches!(
            repo.get(deleted).await,
            Err(StoreError::NotFound { entity: "topic" })
        ));
        assert!(repo.topics_of(orphaned).await?.is_empty());
        assert_eq!(repo.papers_in(remaining).await?, vec![shared]);
        db.call(move |db| {
            let cascading_rows: i64 = db.query_one(
                "SELECT (SELECT COUNT(*) FROM topic_paper WHERE topic_id = ?1)
                      + (SELECT COUNT(*) FROM connection)
                      + (SELECT COUNT(*) FROM connection_override)
                      + (SELECT COUNT(*) FROM graph_layout)
                      + (SELECT COUNT(*) FROM conversation)
                      + (SELECT COUNT(*) FROM note)",
                [deleted.get()],
                |row| row.get(0),
            )?;
            assert_eq!(cascading_rows, 0);
            Ok(())
        })
        .await?;
        Ok(())
    }

    #[tokio::test]
    async fn missing_topics_and_papers_report_the_missing_entity() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let topic = repo.create(TopicName::new("Ecology")?, None).await?;
        let paper = insert_paper(&db).await?;
        let absent_topic = TopicId::new(-1);
        let absent_paper = PaperId::new(-1);

        for result in [
            repo.rename(absent_topic, TopicName::new("Unknown")?).await,
            repo.set_description(absent_topic, None).await,
            repo.set_similarity_threshold(absent_topic, 0.5).await,
            repo.delete(absent_topic).await,
            repo.add_paper(absent_topic, paper).await,
            repo.remove_paper(absent_topic, paper).await,
            repo.papers_in(absent_topic).await.map(|_| ()),
        ] {
            assert!(matches!(
                result,
                Err(StoreError::NotFound { entity: "topic" })
            ));
        }
        for result in [
            repo.add_paper(topic, absent_paper).await,
            repo.remove_paper(topic, absent_paper).await,
            repo.topics_of(absent_paper).await.map(|_| ()),
        ] {
            assert!(matches!(
                result,
                Err(StoreError::NotFound { entity: "paper" })
            ));
        }
        Ok(())
    }

    #[tokio::test]
    async fn invalid_stored_topic_values_return_corrupt() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = TopicRepo::new(db.clone());
        let topic = repo.create(TopicName::new("Ecology")?, None).await?;
        db.call(move |db| {
            // This text passes SQLite's length check, which stops counting at the NUL.
            let too_long = format!("a\0{}", "b".repeat(2_000));
            db.execute(
                "UPDATE topic SET description = ?1 WHERE id = ?2",
                params![too_long, topic.get()],
            )?;
            Ok(())
        })
        .await?;
        assert!(matches!(
            repo.get(topic).await,
            Err(StoreError::Corrupt { .. })
        ));

        assert!(matches!(repo.list().await, Err(StoreError::Corrupt { .. })));

        db.call(move |db| {
            db.execute(
                "UPDATE topic SET description = NULL, updated_at = 'invalid' WHERE id = ?1",
                [topic.get()],
            )?;
            Ok(())
        })
        .await?;
        assert!(matches!(repo.list().await, Err(StoreError::Corrupt { .. })));
        Ok(())
    }
}
