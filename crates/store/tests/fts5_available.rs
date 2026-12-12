use rusqlite::Connection;

#[test]
fn bundled_sqlite_supports_fts5_match_and_bm25() -> rusqlite::Result<()> {
    println!("Bundled SQLite version {}", rusqlite::version());
    let connection = Connection::open_in_memory()?;
    connection.execute_batch(
        "CREATE VIRTUAL TABLE t USING fts5(x);
         INSERT INTO t (x) VALUES ('quantum mechanics'), ('graph theory');",
    )?;

    let (text, score): (String, f64) = connection.query_one(
        "SELECT x, bm25(t) FROM t WHERE t MATCH ?1",
        ["quantum"],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    assert_eq!(text, "quantum mechanics");
    assert!(
        score.is_finite(),
        "expected a finite BM25 score, got {score}"
    );
    Ok(())
}
