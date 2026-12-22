//! SQLite connection setup, embedded migrations, and blocking database work.

use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use domain::error::AppError;
use rusqlite::{Connection, ErrorCode, TransactionBehavior, config::DbConfig, ffi};
use thiserror::Error;
use tokio::task::{self, JoinError};

const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_topic_evidence_graph.sql"),
    include_str!("../migrations/0003_local_passage_vectors.sql"),
    include_str!("../migrations/0004_bge_vectors.sql"),
    include_str!("../migrations/0005_answer_activity.sql"),
    include_str!("../migrations/0006_bge_large.sql"),
];
const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;
static NEXT_INCIDENT: AtomicU64 = AtomicU64::new(1);

/// A database failure with details for local diagnostics.
#[derive(Debug, Error)]
pub enum StoreError {
    /// SQLite could not complete an operation.
    #[error("sqlite error: {0}")]
    Sqlite(#[source] rusqlite::Error),
    /// SQLite failed to apply an embedded migration.
    #[error("database migration {version} failed: {source}")]
    Migration {
        /// The schema version targeted by the migration.
        version: i64,
        /// The SQLite failure that aborted the migration.
        #[source]
        source: rusqlite::Error,
    },
    /// The database requires a newer application version.
    #[error("database schema version {found} is newer than supported version {supported}")]
    NewerSchema {
        /// The schema version recorded in the database.
        found: i64,
        /// The latest version supported by this binary.
        supported: i64,
    },
    /// SQLite did not enable a required connection setting.
    #[error("sqlite {pragma} returned {actual}, expected {expected}")]
    Configuration {
        /// The SQLite pragma used to apply the setting.
        pragma: &'static str,
        /// The expected result of applying the setting.
        expected: &'static str,
        /// The result SQLite returned.
        actual: String,
    },
    /// A previous database operation unwound while holding the connection lock.
    #[error("database connection lock is poisoned")]
    Poisoned,
    /// The blocking database task failed to complete.
    #[error("database task failed: {0}")]
    TaskFailed(#[from] JoinError),
    /// The requested entity is missing.
    #[error("{entity} not found")]
    NotFound {
        /// The user-facing name of the entity kind.
        entity: &'static str,
    },
    /// An operation would violate a unique constraint.
    #[error("database conflict: {what}")]
    Conflict {
        /// The constraint that was violated.
        what: String,
    },
    /// A value stored in the database is invalid.
    #[error("invalid stored data: {what}")]
    Corrupt {
        /// Details about the invalid value.
        what: String,
    },
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        if error.sqlite_error().is_some_and(|failure| {
            failure.code == ErrorCode::ConstraintViolation
                && failure.extended_code.get() == ffi::SQLITE_CONSTRAINT_UNIQUE
        }) {
            return Self::Conflict {
                what: error.to_string(),
            };
        }
        Self::Sqlite(error)
    }
}

impl From<StoreError> for AppError {
    fn from(error: StoreError) -> Self {
        if let StoreError::NotFound { entity } = error {
            return Self::not_found(entity);
        }

        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let sequence = NEXT_INCIDENT.fetch_add(1, Ordering::Relaxed);
        let incident_id = format!("{seconds:x}-{sequence:x}");
        tracing::error!(%incident_id, ?error, "database operation failed");
        Self::Internal { incident_id }
    }
}

/// A cheaply cloned handle to a single SQLite connection.
#[derive(Clone, Debug)]
pub struct Db {
    connection: Arc<Mutex<Connection>>,
}

impl Db {
    /// Opens or creates a database file and applies any pending migrations.
    /// The parent directory must already exist.
    ///
    /// # Errors
    ///
    /// Returns an error if opening, configuring, or migrating the database fails,
    /// or if the database uses an unsupported schema version.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        Self::initialize(Connection::open(path)?, "wal")
    }

    /// Creates a migrated in-memory database for tests.
    ///
    /// # Errors
    ///
    /// Returns an error if opening, configuring, or migrating the database fails.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::initialize(Connection::open_in_memory()?, "memory")
    }

    fn initialize(
        mut connection: Connection,
        expected_mode: &'static str,
    ) -> Result<Self, StoreError> {
        // Closing a rejected connection must not checkpoint an existing WAL.
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        connection.pragma_update(None, "busy_timeout", 5000)?;
        // Check compatibility before setting a persistent pragma or running migrations.
        let version = schema_version(&connection)?;

        let mode: String =
            connection.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
        if mode != expected_mode {
            return Err(StoreError::Configuration {
                pragma: "journal_mode",
                expected: expected_mode,
                actual: mode,
            });
        }

        connection.pragma_update(None, "foreign_keys", "ON")?;
        let foreign_keys: i64 =
            connection.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
        if foreign_keys != 1 {
            return Err(StoreError::Configuration {
                pragma: "foreign_keys",
                expected: "1",
                actual: foreign_keys.to_string(),
            });
        }
        connection.pragma_update(None, "synchronous", "NORMAL")?;

        migrate(&mut connection, version)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    /// Runs an operation with exclusive access to the connection on Tokio's blocking pool.
    ///
    /// # Errors
    ///
    /// Returns the operation's error, [`StoreError::Poisoned`] if the lock is poisoned,
    /// or [`StoreError::TaskFailed`] if the task panics or is cancelled.
    ///
    /// # Panics
    ///
    /// Panics if polled outside a Tokio runtime.
    pub async fn call<F, R>(&self, f: F) -> Result<R, StoreError>
    where
        F: FnOnce(&mut Connection) -> Result<R, StoreError> + Send + 'static,
        R: Send + 'static,
    {
        let connection = Arc::clone(&self.connection);
        task::spawn_blocking(move || {
            let mut connection = connection.lock().map_err(|_| StoreError::Poisoned)?;
            f(&mut connection)
        })
        .await?
    }
}

fn schema_version(connection: &Connection) -> Result<i64, StoreError> {
    let found = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if found > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found,
            supported: SCHEMA_VERSION,
        });
    }
    if found < 0 {
        return Err(StoreError::Corrupt {
            what: format!("negative schema version {found}"),
        });
    }
    Ok(found)
}

fn migrate(connection: &mut Connection, current: i64) -> Result<(), StoreError> {
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        let migration_error = |source| StoreError::Migration { version, source };
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(migration_error)?;
        // Another opener may have migrated while this connection waited for the write lock.
        if schema_version(&transaction)? >= version {
            continue;
        }
        transaction.execute_batch(sql).map_err(migration_error)?;
        transaction
            .pragma_update(None, "user_version", version)
            .map_err(migration_error)?;
        transaction.commit().map_err(migration_error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fresh_database_has_version_four_and_all_tables() -> Result<(), StoreError> {
        Db::open_in_memory()?
            .call(|connection| {
                assert_eq!(schema_version(connection)?, SCHEMA_VERSION);
                let tables: i64 = connection.query_one(
                    "SELECT count(*) FROM pragma_table_list
                     WHERE schema = 'main' AND type = 'table' AND strict = 1",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(tables, 20);
                let fts_type: String = connection.query_one(
                    "SELECT type FROM pragma_table_list WHERE schema = 'main' AND name = 'passage_fts'",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(fts_type, "virtual");
                assert_graph_schema(connection)?;
                Ok(())
            })
            .await
    }

    #[test]
    fn migration_keeps_existing_vectors_and_isolates_bge() -> Result<(), StoreError> {
        let mut db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE passage (id INTEGER PRIMARY KEY); INSERT INTO passage VALUES (1);
             CREATE TABLE message (id INTEGER PRIMARY KEY, role TEXT);
             INSERT INTO message VALUES (1, 'assistant');",
        )?;
        db.execute_batch(include_str!("../migrations/0003_local_passage_vectors.sql"))?;
        db.execute_batch("INSERT INTO passage_local_vector VALUES (1,'old',zeroblob(2048)); PRAGMA user_version=3;")?;
        migrate(&mut db, 3)?;
        assert!(db.query_row(
            "SELECT activity IS NULL FROM message WHERE id=1",
            [],
            |row| row.get::<_, bool>(0)
        )?);
        let model = domain::settings::BGE_M3;
        let insert = "INSERT INTO passage_local_vector VALUES(1,?1,zeroblob(?2))";
        assert!(db.execute(insert, (model, 2048)).is_err());
        db.execute(insert, (model, 4096))?;
        assert!(
            db.execute(insert, (domain::settings::BGE_LARGE, 2048))
                .is_err()
        );
        db.execute(insert, (domain::settings::BGE_LARGE, 4096))?;
        let old: Vec<u8> = db.query_row(
            "SELECT vector FROM passage_local_vector WHERE model='old'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(old, vec![0_u8; 2048]);
        Ok(())
    }

    #[test]
    fn upgrades_activity_workspaces_without_replaying_the_column() -> Result<(), StoreError> {
        let mut db = Connection::open_in_memory()?;
        for sql in &MIGRATIONS[..5] {
            db.execute_batch(sql)?;
        }
        db.pragma_update(None, "user_version", 5)?;
        migrate(&mut db, 5)?;
        assert_eq!(schema_version(&db)?, SCHEMA_VERSION);
        db.prepare("SELECT activity FROM message")?;
        Ok(())
    }

    fn assert_graph_schema(connection: &Connection) -> Result<(), StoreError> {
        let indexes: i64 = connection.query_one(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'index' AND name IN (
                'connection_by_topic_paper_a', 'connection_by_topic_paper_b',
                'connection_override_by_paper_a', 'connection_override_by_paper_b',
                'graph_layout_by_paper'
             )",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(indexes, 5);
        let violations: i64 =
            connection.query_one("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })?;
        assert_eq!(violations, 0);
        Ok(())
    }

    #[tokio::test]
    async fn upgrade_from_version_one_preserves_graph_evidence_visibility_and_pins()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("legacy.db");
        let legacy = Connection::open(&path)?;
        legacy.pragma_update(None, "foreign_keys", "ON")?;
        legacy.execute_batch(MIGRATIONS[0])?;
        let citation = r#"{"Cites":{"reference_id":31,"citing_sentence":"Original [1].","citing_passage_id":51}}"#;
        let similarity = r#"{"Similar":{"score":0.75,"description":"Both use the same method [S1, S2].","cited_passage_ids":[51,52]}}"#;
        legacy.execute_batch(
            "INSERT INTO topic (id,name,name_key,created_at,updated_at)
             VALUES (1,'Physics','physics','','');
             INSERT INTO paper (id,title,status,metadata_source,created_at,updated_at)
             VALUES (11,'First','ready','pdf','',''), (12,'Second','ready','pdf','','');
             INSERT INTO topic_paper VALUES (1,11,''),(1,12,'');
             INSERT INTO graph_layout VALUES (1,11,1.5,8.25,1);
             INSERT INTO connection_override VALUES (1,'cites',11,12,'hidden'),
                                                    (1,'similar',11,12,'removed');",
        )?;
        legacy.execute(
            "INSERT INTO connection VALUES
                (21,1,'cites',11,12,1,'cites',NULL,?1,NULL,'auto','old'),
                (22,1,'similar',11,12,0,'similar',NULL,?2,0.75,'auto','old'),
                (23,1,'manual',12,11,1,'Compare','Original annotation',NULL,NULL,'manual','old')",
            rusqlite::params![citation, similarity],
        )?;
        legacy.pragma_update(None, "user_version", 1)?;
        drop(legacy);

        Db::open(&path)?
            .call(move |connection| {
                assert_eq!(schema_version(connection)?, SCHEMA_VERSION);
                assert_graph_schema(connection)?;
                let rows = connection
                    .prepare(
                        "SELECT id,kind,paper_a,paper_b,directed,note,evidence,created_at
                     FROM connection ORDER BY id",
                    )?
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, i64>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, bool>(4)?,
                            row.get::<_, Option<String>>(5)?,
                            row.get::<_, Option<String>>(6)?,
                            row.get::<_, String>(7)?,
                        ))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(
                    rows,
                    [
                        (
                            21,
                            "cites".into(),
                            11,
                            12,
                            true,
                            None,
                            Some(citation.into()),
                            "old".into()
                        ),
                        (
                            22,
                            "similar".into(),
                            11,
                            12,
                            false,
                            None,
                            Some(similarity.into()),
                            "old".into()
                        ),
                        (
                            23,
                            "manual".into(),
                            12,
                            11,
                            true,
                            Some("Original annotation".into()),
                            None,
                            "old".into()
                        ),
                    ]
                );
                let overrides = connection
                    .prepare("SELECT action FROM connection_override ORDER BY kind")?
                    .query_map([], |row| row.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(overrides, ["hidden", "removed"]);
                let pin = connection.query_one(
                    "SELECT x,y,pinned FROM graph_layout WHERE topic_id=1 AND paper_id=11",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, f64>(0)?,
                            row.get::<_, f64>(1)?,
                            row.get::<_, bool>(2)?,
                        ))
                    },
                )?;
                assert_eq!(pin, (1.5, 8.25, true));
                assert!(connection.query_one(
                    "SELECT graph_refresh_flag FROM topic WHERE id=1",
                    [],
                    |row| row.get::<_, bool>(0)
                )?);

                let create_shared = "INSERT INTO connection VALUES
                    (24,1,'shared_references',11,12,0,'shared_references',NULL,?1,NULL,'auto','')";
                for invalid in [
                    r#"{}"#,
                    r#"{"SharedReferences":{"work_count":0}}"#,
                    r#"{"SharedReferences":{"work_count":1.5}}"#,
                ] {
                    assert!(connection.execute(create_shared, [invalid]).is_err());
                }
                connection.execute(create_shared, [r#"{"SharedReferences":{"work_count":1}}"#])?;
                connection.execute(
                    "INSERT INTO connection_override VALUES (1,'shared_references',11,12,'hidden')",
                    [],
                )?;
                assert_graph_schema(connection)
            })
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn graph_refresh_follows_shared_paper_changes_and_rolls_back_with_them()
    -> Result<(), StoreError> {
        use crate::{
            passages::{NewPassage, PassageRepo},
            references::{NewReference, ReferenceRepo},
        };
        use domain::{enums::ReferenceSource, ids::PaperId};

        let db = Db::open_in_memory()?;
        db.call(|connection| {
            connection.execute_batch(
                "INSERT INTO topic (id,name,name_key,created_at,updated_at) VALUES
                    (1,'One','one','',''), (2,'Two','two','',''), (3,'Three','three','','');
                 INSERT INTO paper (id,title,status,metadata_source,created_at,updated_at)
                 VALUES (1,'Shared','ready','pdf','','');
                 INSERT INTO topic_paper VALUES (1,1,''), (2,1,'');",
            )?;
            assert_eq!(dirty_topics(connection)?, [1, 2, 3]);
            connection.execute("UPDATE topic SET graph_refresh_flag=0", [])?;
            Ok(())
        })
        .await?;

        let paper = PaperId::new(1);
        let reference = NewReference {
            ordinal: 1,
            raw_text: "Original reference".into(),
            doi: None,
            arxiv_id: None,
            openalex_id: None,
            title_guess: None,
            first_author_guess: None,
            year_guess: None,
            source: ReferenceSource::Parsed,
        };
        let references = ReferenceRepo::new(db.clone());
        assert!(matches!(
            references
                .replace_for_paper(paper, vec![reference.clone(), reference])
                .await,
            Err(StoreError::Conflict { .. })
        ));
        db.call(|connection| {
            assert!(dirty_topics(connection)?.is_empty());
            Ok(())
        })
        .await?;

        let passages = PassageRepo::new(db.clone());
        passages
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: 4,
                    section: None,
                    text: "Body".into(),
                    is_reference: false,
                }],
            )
            .await?;
        db.call(|connection| {
            assert_eq!(dirty_topics(connection)?, [1, 2]);
            connection.execute("UPDATE topic SET graph_refresh_flag=0", [])?;
            Ok(())
        })
        .await?;

        references.replace_for_paper(paper, vec![]).await?;
        db.call(|connection| {
            assert_eq!(dirty_topics(connection)?, [1, 2]);
            connection.execute("UPDATE topic SET graph_refresh_flag=0", [])?;
            connection.execute(
                "UPDATE paper SET title='Revised',status='processing' WHERE id=1",
                [],
            )?;
            assert_eq!(dirty_topics(connection)?, [1, 2]);
            connection.execute("UPDATE topic SET graph_refresh_flag=0", [])?;
            let transaction = connection.transaction()?;
            transaction.execute(
                "DELETE FROM topic_paper WHERE topic_id=2 AND paper_id=1",
                [],
            )?;
            assert_eq!(dirty_topics(&transaction)?, [2]);
            transaction.rollback()?;
            assert!(dirty_topics(connection)?.is_empty());
            connection.execute(
                "DELETE FROM topic_paper WHERE topic_id=2 AND paper_id=1",
                [],
            )?;
            assert_eq!(dirty_topics(connection)?, [2]);
            Ok(())
        })
        .await
    }

    fn dirty_topics(connection: &Connection) -> Result<Vec<i64>, StoreError> {
        Ok(connection
            .prepare("SELECT id FROM topic WHERE graph_refresh_flag=1 ORDER BY id")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }

    #[tokio::test]
    async fn file_database_uses_wal_and_reopens_without_migrating_again()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("notebook.db");
        let db = Db::open(&path)?;
        db.call(|connection| {
            let mode: String =
                connection.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
            let timeout: i64 =
                connection.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
            let synchronous: i64 =
                connection.pragma_query_value(None, "synchronous", |row| row.get(0))?;
            assert_eq!(mode, "wal");
            assert_eq!(timeout, 5000);
            assert_eq!(synchronous, 1);

            connection.execute_batch(
                "INSERT INTO topic (id, name, name_key, created_at, updated_at)
                 VALUES (1, 'Physics', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');",
            )?;
            Ok(())
        })
        .await?;
        drop(db);

        let reopened = Db::open(&path)?;
        let topic: String = reopened
            .call(|connection| {
                assert_eq!(schema_version(connection)?, SCHEMA_VERSION);
                Ok(connection
                    .query_one("SELECT name FROM topic WHERE id = 1", [], |row| row.get(0))?)
            })
            .await?;
        assert_eq!(topic, "Physics");
        Ok(())
    }

    #[tokio::test]
    async fn rejects_foreign_key_violations() -> Result<(), StoreError> {
        let result = Db::open_in_memory()?
            .call(|connection| {
                connection.execute_batch(
                    "INSERT INTO topic_paper (topic_id, paper_id, added_at)
                     VALUES (1, 1, '2026-12-12T00:00:00Z');",
                )?;
                Ok(())
            })
            .await;

        assert!(
            matches!(result, Err(StoreError::Sqlite(error)) if error.sqlite_error()
            .is_some_and(|failure| failure.extended_code.get() == ffi::SQLITE_CONSTRAINT_FOREIGNKEY))
        );
        Ok(())
    }

    #[test]
    fn refuses_newer_schema_without_changing_the_file() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("notebook.db");
        let connection = Connection::open(&path)?;
        connection.pragma_update(None, "user_version", 99)?;
        drop(connection);
        let original = std::fs::read(&path)?;

        let error = Db::open(&path).expect_err("schema version 99 must be refused");

        assert!(matches!(
            error,
            StoreError::NewerSchema {
                found: 99,
                supported: SCHEMA_VERSION
            }
        ));
        assert_eq!(std::fs::read(&path)?, original);
        Ok(())
    }

    #[test]
    fn refuses_newer_schema_without_checkpointing_its_wal() -> Result<(), Box<dyn std::error::Error>>
    {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("notebook.db");
        let wal_path = directory.path().join("notebook.db-wal");
        let connection = Connection::open(&path)?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "user_version", 99)?;
        drop(connection);
        let original_db = std::fs::read(&path)?;
        let original_wal = std::fs::read(&wal_path)?;

        let error = Db::open(&path).expect_err("schema version 99 in the WAL must be refused");

        assert!(matches!(
            error,
            StoreError::NewerSchema {
                found: 99,
                supported: SCHEMA_VERSION
            }
        ));
        assert_eq!(std::fs::read(&path)?, original_db);
        assert_eq!(std::fs::read(&wal_path)?, original_wal);
        Ok(())
    }

    #[test]
    fn failed_migration_rolls_back_schema_changes() -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("notebook.db");
        let connection = Connection::open(&path)?;
        connection.execute_batch("CREATE TABLE paper (id INTEGER PRIMARY KEY);")?;
        drop(connection);

        let error = Db::open(&path).expect_err("the existing paper table must fail migration 1");

        assert!(matches!(error, StoreError::Migration { version: 1, .. }));
        let connection = Connection::open(&path)?;
        assert_eq!(schema_version(&connection)?, 0);
        let topic_tables: i64 = connection.query_one(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table' AND name = 'topic'",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(topic_tables, 0);
        Ok(())
    }

    #[tokio::test]
    async fn call_runs_off_the_runtime_thread_and_returns_the_closure_error()
    -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let runtime_thread = std::thread::current().id();
        let result = db
            .call(move |_| {
                assert_ne!(std::thread::current().id(), runtime_thread);
                Err::<(), _>(StoreError::NotFound { entity: "topic" })
            })
            .await;

        assert!(matches!(
            result,
            Err(StoreError::NotFound { entity: "topic" })
        ));
        Ok(())
    }

    #[tokio::test]
    async fn call_reports_task_panics_and_lock_poisoning() -> Result<(), StoreError> {
        let db = Db::open_in_memory()?;
        let result = db.call::<_, ()>(|_| panic!("intentional test panic")).await;

        assert!(matches!(result, Err(StoreError::TaskFailed(error)) if error.is_panic()));
        assert!(matches!(
            db.call(|_| Ok(())).await,
            Err(StoreError::Poisoned)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn unique_constraint_violation_maps_to_conflict() -> Result<(), StoreError> {
        let result = Db::open_in_memory()?
            .call(|connection| {
                connection.execute_batch(
                    "INSERT INTO topic (name, name_key, created_at, updated_at)
                     VALUES ('Physics', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z'),
                            ('PHYSICS', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');",
                )?;
                Ok(())
            })
            .await;

        assert!(matches!(result, Err(StoreError::Conflict { .. })));
        Ok(())
    }

    #[test]
    fn application_errors_expose_entity_names_or_incident_ids() {
        assert_eq!(
            AppError::from(StoreError::NotFound { entity: "topic" }),
            AppError::not_found("topic")
        );

        let internal = || {
            AppError::from(StoreError::Corrupt {
                what: "SELECT name FROM topic in /local/notebook.db".into(),
            })
        };
        let first = internal();
        let AppError::Internal { ref incident_id } = first else {
            panic!("expected an internal application error");
        };

        assert!(!incident_id.is_empty());
        assert_ne!(first, internal());
        assert_eq!(
            first.to_string(),
            format!("Something went wrong. Incident {incident_id} is in the local log.")
        );
    }
}
