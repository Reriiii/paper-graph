use domain::values::TopicName;
use rusqlite::{Connection, Error, ffi, params};

const MIGRATION: &str = include_str!("../migrations/0001_init.sql");
const TIMESTAMP: &str = "2026-12-12T00:00:00Z";

fn migrated_connection() -> rusqlite::Result<Connection> {
    let connection = Connection::open_in_memory()?;
    connection.execute_batch("PRAGMA foreign_keys = ON;")?;
    connection.execute_batch(MIGRATION)?;
    Ok(connection)
}

fn assert_constraint(result: rusqlite::Result<usize>, expected: i32) {
    let code = result
        .as_ref()
        .err()
        .and_then(Error::sqlite_error)
        .map(|error| error.extended_code.get());
    assert_eq!(code, Some(expected), "statement returned {result:?}");
}

fn insert_paper(db: &Connection, id: i64) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO paper (id, title, status, metadata_source, created_at, updated_at)
         VALUES (?1, 'Sample paper', 'ready', 'pdf', ?2, ?2)",
        params![id, TIMESTAMP],
    )?;
    Ok(())
}

fn insert_passage(db: &Connection) -> rusqlite::Result<()> {
    db.execute(
        "INSERT INTO passage (id, paper_id, ordinal, page_start, page_end, char_start, char_end, text)
         VALUES (1, 1, 0, 1, 1, 0, 16, 'quantum dynamics')",
        [],
    )?;
    Ok(())
}

#[test]
fn migration_creates_all_strict_entity_tables_and_the_fts_table() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    let tables = [
        "topic",
        "paper",
        "paper_file",
        "author",
        "paper_author",
        "topic_paper",
        "passage",
        "reference",
        "connection",
        "connection_override",
        "graph_layout",
        "conversation",
        "message",
        "citation",
        "note",
        "usage_record",
        "job",
        "scholar_cache",
    ];
    for table in tables {
        let strict: i64 = db.query_one(
            "SELECT strict FROM pragma_table_list WHERE schema = 'main' AND type = 'table' AND name = ?1",
            [table],
            |row| row.get(0),
        )?;
        assert_eq!(strict, 1, "{table} must be STRICT");
    }
    let fts_type: String = db.query_one(
        "SELECT type FROM pragma_table_list WHERE schema = 'main' AND name = 'passage_fts'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(fts_type, "virtual");
    Ok(())
}

#[test]
fn fts_match_tracks_passage_insert_update_and_delete() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    insert_paper(&db, 1)?;
    let matches = |query: &str| -> rusqlite::Result<i64> {
        db.query_one(
            "SELECT count(*) FROM passage_fts WHERE passage_fts MATCH ?1",
            [query],
            |row| row.get(0),
        )
    };

    insert_passage(&db)?;
    assert_eq!(matches("quantum")?, 1);
    db.execute(
        "UPDATE passage SET text = 'classical dynamics' WHERE id = 1",
        [],
    )?;
    assert_eq!(matches("quantum")?, 0);
    assert_eq!(matches("classical")?, 1);
    db.execute("DELETE FROM passage WHERE id = 1", [])?;
    assert_eq!(matches("classical")?, 0);
    Ok(())
}

#[test]
fn paper_rejects_each_duplicate_identifier_but_allows_multiple_nulls() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    let insert = "INSERT INTO paper
         (title, doi, arxiv_id, openalex_id, content_hash, status, metadata_source, created_at, updated_at)
         VALUES ('Sample paper', ?1, ?2, ?3, ?4, 'metadata_only', 'identifier', ?5, ?5)";
    let doi = "10.1234/quantum";
    let arxiv = "2401.01234";
    let openalex = "W12345";
    let hash = "a".repeat(64);
    db.execute(insert, params![doi, arxiv, openalex, hash, TIMESTAMP])?;

    for keys in [
        [Some(doi), None, None, None],
        [None, Some(arxiv), None, None],
        [None, None, Some(openalex), None],
        [None, None, None, Some(hash.as_str())],
    ] {
        let [doi, arxiv, openalex, hash] = keys;
        assert_constraint(
            db.execute(insert, params![doi, arxiv, openalex, hash, TIMESTAMP]),
            ffi::SQLITE_CONSTRAINT_UNIQUE,
        );
    }
    insert_paper(&db, 2)?;
    insert_paper(&db, 3)?;
    Ok(())
}

#[test]
fn topic_name_key_rejects_unicode_case_variants() -> Result<(), Box<dyn std::error::Error>> {
    let db = migrated_connection()?;
    let original = TopicName::new("Écologie")?;
    let lowercase = TopicName::new("écologie")?;
    let insert =
        "INSERT INTO topic (name, name_key, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)";
    db.execute(
        insert,
        params![original.as_str(), original.normalized_key(), TIMESTAMP],
    )?;

    assert_constraint(
        db.execute(
            insert,
            params![lowercase.as_str(), lowercase.normalized_key(), TIMESTAMP],
        ),
        ffi::SQLITE_CONSTRAINT_UNIQUE,
    );
    let display_name: String = db.query_one("SELECT name FROM topic", [], |row| row.get(0))?;
    assert_eq!(display_name, original.as_str());
    Ok(())
}

#[test]
fn paper_rejects_invalid_status_and_missing_failure_reason() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    insert_paper(&db, 1)?;
    for status in ["Ready", "failed"] {
        assert_constraint(
            db.execute("UPDATE paper SET status = ?1 WHERE id = 1", [status]),
            ffi::SQLITE_CONSTRAINT_CHECK,
        );
    }
    Ok(())
}

#[test]
fn deleting_a_topic_preserves_its_papers_and_usage_history() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    insert_paper(&db, 1)?;
    db.execute_batch(
        "INSERT INTO topic (id, name, name_key, created_at, updated_at)
             VALUES (1, 'Physics', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');
         INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (1, 1, '2026-12-12T00:00:00Z');
         INSERT INTO usage_record (at, operation, topic_id, model, input_tokens, output_tokens, estimated_cost_usd)
             VALUES ('2026-12-12T00:00:00Z', 'answer', 1, 'model', 20, 10, 0.01);
         DELETE FROM topic WHERE id = 1;",
    )?;

    let paper_id: i64 = db.query_one("SELECT id FROM paper", [], |row| row.get(0))?;
    let memberships: i64 =
        db.query_one("SELECT count(*) FROM topic_paper", [], |row| row.get(0))?;
    let usage_topic: Option<i64> =
        db.query_one("SELECT topic_id FROM usage_record", [], |row| row.get(0))?;
    assert_eq!((paper_id, memberships, usage_topic), (1, 0, None));
    Ok(())
}

#[test]
fn connection_requires_both_memberships_and_disappears_when_one_is_removed() -> rusqlite::Result<()>
{
    let db = migrated_connection()?;
    insert_paper(&db, 1)?;
    insert_paper(&db, 2)?;
    db.execute_batch(
        "INSERT INTO topic (id, name, name_key, created_at, updated_at)
             VALUES (1, 'Physics', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');
         INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (1, 1, '2026-12-12T00:00:00Z');",
    )?;
    let insert = "INSERT INTO connection (topic_id, kind, paper_a, paper_b, directed, label, origin, created_at)
         VALUES (1, 'manual', 1, 2, 1, 'Inspired by', 'manual', ?1)";
    assert_constraint(
        db.execute(insert, [TIMESTAMP]),
        ffi::SQLITE_CONSTRAINT_FOREIGNKEY,
    );

    db.execute(
        "INSERT INTO topic_paper (topic_id, paper_id, added_at) VALUES (1, 2, ?1)",
        [TIMESTAMP],
    )?;
    db.execute(insert, [TIMESTAMP])?;
    db.execute(
        "DELETE FROM topic_paper WHERE topic_id = 1 AND paper_id = 2",
        [],
    )?;

    let connections: i64 = db.query_one("SELECT count(*) FROM connection", [], |row| row.get(0))?;
    let papers: i64 = db.query_one("SELECT count(*) FROM paper", [], |row| row.get(0))?;
    assert_eq!((connections, papers), (0, 2));
    Ok(())
}

#[test]
fn deleting_a_paper_clears_citation_passage_and_preserves_the_snapshot() -> rusqlite::Result<()> {
    let db = migrated_connection()?;
    insert_paper(&db, 1)?;
    insert_passage(&db)?;
    db.execute_batch(
        "INSERT INTO topic (id, name, name_key, created_at, updated_at)
             VALUES (1, 'Physics', 'physics', '2026-12-12T00:00:00Z', '2026-12-12T00:00:00Z');
         INSERT INTO conversation (id, topic_id, title, created_at)
             VALUES (1, 1, 'Question', '2026-12-12T00:00:00Z');
         INSERT INTO message (id, conversation_id, ordinal, role, content, outcome)
             VALUES (1, 1, 0, 'assistant', 'Quantum dynamics [S1].', 'answered');
         INSERT INTO citation (id, message_id, marker, passage_id, snapshot_paper_title, snapshot_page, snapshot_quote)
             VALUES (1, 1, 'S1', 1, 'Sample paper', '1', 'quantum dynamics');
         DELETE FROM paper WHERE id = 1;",
    )?;

    let citation: (Option<i64>, String, String, String) = db.query_one(
        "SELECT passage_id, snapshot_paper_title, snapshot_page, snapshot_quote FROM citation WHERE id = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    assert_eq!(
        citation,
        (
            None,
            "Sample paper".into(),
            "1".into(),
            "quantum dynamics".into()
        )
    );
    Ok(())
}
