//! Bounded reads of evidence in the active topic.

use std::collections::HashSet;

use domain::{
    evidence_graph::EvidenceSource,
    ids::{PassageId, TopicId},
};
use rusqlite::{Row, params};

use crate::db::{Db, StoreError};

const SQL_LIMIT: u16 = 48;
const LIMIT: usize = SQL_LIMIT as usize;
const RECENT_CITATIONS: u16 = 192;
const SOURCE_COLUMNS: &str =
    "ps.id, ps.paper_id, substr(p.title,1,500), ps.page_start, ps.page_end,
    EXISTS(SELECT 1 FROM paper_file f WHERE f.paper_id=ps.paper_id)";
const LIVE: &str = "JOIN paper p ON p.id=ps.paper_id
    JOIN topic_paper tp ON tp.paper_id=p.id AND tp.topic_id=?1";
const READY: &str = "p.status='ready' AND ps.in_references=0 AND ps.text<>''";
const TABLE: &str = "ps.text LIKE 'Table %' AND instr(ps.text, char(10))>0
    AND instr(ps.text, ' | ')>0 AND ps.page_start=ps.page_end";

fn source(row: &Row<'_>) -> rusqlite::Result<EvidenceSource> {
    Ok(EvidenceSource {
        passage: PassageId::new(row.get(0)?),
        paper: domain::ids::PaperId::new(row.get(1)?),
        title: row.get(2)?,
        first_page: row.get(3)?,
        last_page: row.get(4)?,
        has_pdf: row.get(5)?,
        excerpt: row.get(6)?,
    })
}

/// Return current sources in rank order for search, or recent citations and table rows by default.
///
/// # Errors
/// Returns a database error if the current topic snapshot cannot be read.
pub async fn topic_sources(
    db: &Db,
    topic: TopicId,
    ranked: Option<Vec<(PassageId, String)>>,
) -> Result<(Vec<EvidenceSource>, bool), StoreError> {
    db.call(move |db| {
        let tx = db.transaction()?;
        let mut sources = Vec::new();
        if let Some(ranked) = ranked {
            let mut statement = tx.prepare(&format!(
                "SELECT {SOURCE_COLUMNS}, CASE WHEN {TABLE} THEN substr(ps.text,1,1401)
                 WHEN ?3<>'' AND instr(ps.text,?3)>0 THEN ?3
                 ELSE substr(ps.text,1,400) END
                 FROM passage ps {LIVE} WHERE {READY} AND ps.id=?2"
            ))?;
            let limited = ranked.len() > LIMIT;
            for (id, excerpt) in ranked.into_iter().take(LIMIT) {
                let excerpt: String = excerpt.trim_matches('…').chars().take(400).collect();
                if let Some(row) = statement.query(params![topic.get(), id.get(), excerpt])?.next()? {
                    sources.push(source(row)?);
                }
            }
            return Ok((sources, limited));
        }

        let mut tables = tx.prepare(&format!(
            "SELECT {SOURCE_COLUMNS}, substr(ps.text,1,1401)
             FROM passage ps {LIVE} WHERE {READY} AND {TABLE}
             ORDER BY ps.ordinal, ps.paper_id LIMIT ?2"
        ))?;
        let rows = tables.query_map(params![topic.get(), SQL_LIMIT + 1], source)?;
        sources.extend(rows.collect::<Result<Vec<_>, _>>()?);
        let mut seen: HashSet<_> = sources.iter().map(|record| record.passage).collect();
        let mut citations = tx.prepare(&format!(
            "SELECT {SOURCE_COLUMNS}, c.snapshot_quote
             FROM citation c JOIN message m ON m.id=c.message_id AND m.outcome='answered'
             JOIN conversation cv ON cv.id=m.conversation_id AND cv.topic_id=?1
             JOIN passage ps ON ps.id=c.passage_id {LIVE}
             WHERE {READY} AND trim(c.snapshot_quote)<>'' AND instr(ps.text,c.snapshot_quote)>0
             AND c.snapshot_page=CASE WHEN ps.page_start=ps.page_end THEN CAST(ps.page_start AS TEXT)
                 ELSE ps.page_start || '–' || ps.page_end END
             ORDER BY c.id DESC LIMIT ?2"
        ))?;
        for row in citations.query_map(params![topic.get(), RECENT_CITATIONS], source)? {
            let record = row?;
            if seen.insert(record.passage) {
                sources.push(record);
            }
            if sources.len() > LIMIT {
                break;
            }
        }
        let limited = sources.len() > LIMIT;
        sources.truncate(LIMIT);
        Ok((sources, limited))
    })
    .await
}
