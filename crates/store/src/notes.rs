//! Topic notes with independent, immutable citation snapshots.

use std::collections::BTreeMap;

use domain::{
    dto::{Cell, CitationView, ComparisonTable, PaperRef},
    enums::NoteKind,
    error::AppError,
    ids::{MessageId, NoteId, PaperId, PassageId, TopicId},
    notes::{Note, NoteSummary, validate_selection},
};
use rusqlite::{Connection, OptionalExtension, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::{
    db::{Db, StoreError},
    timestamp,
};

const MISSING: StoreError = StoreError::NotFound { entity: "note" };

/// Reads and writes topic notes through the workspace database.
#[derive(Debug, Clone)]
pub struct NoteRepo {
    db: Db,
}

impl NoteRepo {
    /// Use the same connection as the paper and conversation repositories.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Save one freeform note, completed assistant message or comparison.
    ///
    /// # Errors
    /// Returns an error on invalid or stale input, missing sources or failed writes.
    pub async fn save(
        &self,
        topic: TopicId,
        kind: NoteKind,
        title: String,
        content: Option<String>,
        message: Option<MessageId>,
        comparison: Option<ComparisonTable>,
    ) -> Result<NoteId, AppError> {
        check_title(&title)?;
        let mut evidence = BTreeMap::new();
        let (text, table) = match (kind, content, message, comparison) {
            (NoteKind::Freeform, Some(body), None, None) => {
                check_body(&body)?;
                (body, None)
            }
            (NoteKind::Answer | NoteKind::Summary | NoteKind::Overview, None, Some(_), None) => {
                (String::new(), None)
            }
            (NoteKind::Comparison, None, None, Some(table)) => (
                String::new(),
                Some(SavedTable::prepare(table, &mut evidence)?),
            ),
            _ => {
                return Err(AppError::validation(
                    "note",
                    "Supply one source matching this note type.",
                ));
            }
        };
        self.db.call(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if !tx.prepare("SELECT 1 FROM topic WHERE id=?1")?.exists([topic.get()])? {
                return Err(StoreError::NotFound{entity:"topic"});
            }
            let text = if let Some(id)=message {
                tx.query_row(
                    "SELECT m.content FROM message m JOIN conversation c ON c.id=m.conversation_id
                     WHERE m.id=?1 AND c.topic_id=?2 AND m.role='assistant' AND m.outcome='answered'",
                    params![id.get(),topic.get()],|row|row.get(0)
                ).optional()?.ok_or(StoreError::NotFound{entity:"completed answer in this topic"})?
            } else {text};
            let json = if let Some(table)=table {
                table.check_papers(&tx,topic)?;
                Some(serde_json::to_string(&table).map_err(|_|invalid_table())?)
            } else {None};
            let now=timestamp::encode(OffsetDateTime::now_utc())?;
            let id=tx.prepare(
                "INSERT INTO note(topic_id,kind,title,content,source_message_id,comparison,created_at,updated_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?7)"
            )?.insert(params![topic.get(),kind.as_str(),title.trim(),text,message.map(MessageId::get),json,now])?;
            if let Some(source)=message {
                tx.execute(
                    "INSERT INTO citation(note_id,marker,passage_id,snapshot_paper_title,snapshot_page,snapshot_quote)
                     SELECT ?1,marker,passage_id,snapshot_paper_title,snapshot_page,snapshot_quote
                     FROM citation WHERE message_id=?2 ORDER BY id",
                    params![id,source.get()]
                )?;
            }
            for citation in evidence.values() {
                save_evidence(&tx,id,citation)?;
            }
            tx.commit()?;
            Ok(NoteId::new(id))
        }).await.map_err(Into::into)
    }

    /// List the most recently updated notes first.
    ///
    /// # Errors
    /// Returns an error when SQLite fails or stored metadata cannot be decoded.
    pub async fn list(&self, topic: TopicId) -> Result<Vec<NoteSummary>, StoreError> {
        self.db
            .call(move |db| {
                db.prepare(
                    "SELECT id,topic_id,title,kind,updated_at FROM note WHERE topic_id=?1
                        ORDER BY updated_at DESC,id DESC",
                )?
                .query_and_then([topic.get()], read_summary)?
                .collect()
            })
            .await
    }

    /// Read the note and resolve live links in one consistent snapshot.
    ///
    /// # Errors
    /// Returns an error when the note is missing, malformed or unreadable.
    pub async fn get(&self, id: NoteId) -> Result<Note, StoreError> {
        self.db.call(move |db|{
            let tx=db.transaction()?;
            let citations=tx.prepare(
                "SELECT c.marker,c.passage_id,p.paper_id,c.snapshot_paper_title,c.snapshot_page,c.snapshot_quote
                 FROM citation c LEFT JOIN passage p ON p.id=c.passage_id WHERE c.note_id=?1 ORDER BY c.id"
            )?.query_map([id.get()],|row|Ok(CitationView{
                marker:row.get(0)?, passage_id:row.get::<_,Option<i64>>(1)?.map(PassageId::new),
                paper_id:row.get::<_,Option<i64>>(2)?.map(PaperId::new),
                paper_title:row.get(3)?,page:row.get(4)?,quote:row.get(5)?,
            }))?.collect::<Result<Vec<_>,_>>()?;
            let mut query=tx.prepare("SELECT * FROM note WHERE id=?1")?;
            let mut rows=query.query([id.get()])?;
            let row=rows.next()?.ok_or(MISSING)?;
            let comparison=row.get::<_,Option<String>>("comparison")?
                .map(|json|SavedTable::restore(&json,&citations)).transpose()?;
            Ok(Note{
                summary:read_summary(row)?,
                created_at:timestamp::decode(&row.get::<_,String>("created_at")?)?,
                content:row.get("content")?,
                source_message_id:row.get::<_,Option<i64>>("source_message_id")?.map(MessageId::new),
                comparison,citations,
            })
        }).await
    }

    /// Rename any note or replace the body of a researcher-written note.
    ///
    /// # Errors
    /// Returns an error for invalid edits, a missing note or a failed write.
    pub async fn update(
        &self,
        id: NoteId,
        title: Option<String>,
        content: Option<String>,
    ) -> Result<(), AppError> {
        if title.is_none() && content.is_none() {
            return Err(AppError::validation(
                "note",
                "Provide a title or new content.",
            ));
        }
        if let Some(value) = &title {
            check_title(value)?;
        }
        if let Some(value) = &content {
            check_body(value)?;
        }
        let changed=self.db.call(move |db|{
            let count=db.execute(
                "UPDATE note SET title=COALESCE(?1,title),content=COALESCE(?2,content),updated_at=?3
                 WHERE id=?4 AND (?2 IS NULL OR kind='freeform')",
                params![title.as_deref().map(str::trim),content,timestamp::encode(OffsetDateTime::now_utc())?,id.get()]
            )?;
            if count==0 && !db.prepare("SELECT 1 FROM note WHERE id=?1")?.exists([id.get()])? {
                return Err(MISSING);
            }
            Ok(count>0)
        }).await?;
        if !changed {
            return Err(AppError::validation(
                "content",
                "Only freeform notes allow edits to the text.",
            ));
        }
        Ok(())
    }

    /// Delete a note and its own citations.
    ///
    /// # Errors
    /// Returns an error if the note is absent or deletion fails.
    pub async fn delete(&self, id: NoteId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                if db.execute("DELETE FROM note WHERE id=?1", [id.get()])? == 0 {
                    return Err(MISSING);
                }
                Ok(())
            })
            .await
    }
}

fn check_title(title: &str) -> Result<(), AppError> {
    if title.trim().is_empty() || title.chars().count() > 250 {
        return Err(AppError::validation(
            "title",
            "Enter a title of up to 250 characters.",
        ));
    }
    Ok(())
}

fn check_body(text: &str) -> Result<(), AppError> {
    if text.trim().is_empty() || text.len() > 1_000_000 {
        return Err(AppError::validation(
            "content",
            "Enter note text of up to 1 MB.",
        ));
    }
    Ok(())
}

fn read_summary(row: &Row<'_>) -> Result<NoteSummary, StoreError> {
    Ok(NoteSummary {
        id: NoteId::new(row.get("id")?),
        topic_id: TopicId::new(row.get("topic_id")?),
        title: row.get("title")?,
        kind: row
            .get::<_, String>("kind")?
            .parse()
            .map_err(|_| StoreError::Corrupt {
                what: "invalid note type".into(),
            })?,
        updated_at: timestamp::decode(&row.get::<_, String>("updated_at")?)?,
    })
}

// The table retains only markers. Live passage IDs must come from the nullable FK,
// even when SQLite later reuses a deleted passage's integer ID.
#[derive(Serialize, Deserialize)]
struct SavedTable {
    rows: Vec<PaperRef>,
    cols: Vec<String>,
    cells: Vec<Vec<SavedCell>>,
    dropped_uncited_cells: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum SavedCell {
    Cited { text: String, markers: Vec<String> },
    Missing(String),
}

fn invalid_table() -> StoreError {
    StoreError::Corrupt {
        what: "invalid comparison or missing citation".into(),
    }
}

impl SavedTable {
    fn prepare(
        table: ComparisonTable,
        evidence: &mut BTreeMap<String, CitationView>,
    ) -> Result<Self, AppError> {
        let invalid =
            || AppError::validation("comparison", "The comparison or its citations are invalid.");
        let ids = table.rows.iter().map(|p| p.paper_id).collect::<Vec<_>>();
        validate_selection(&ids, &table.cols)?;
        if ids.len() != table.cells.len() {
            return Err(invalid());
        }
        let mut cells = Vec::with_capacity(ids.len());
        for (paper, row) in ids.into_iter().zip(table.cells) {
            if row.len() != table.cols.len() {
                return Err(invalid());
            }
            let mut stored = Vec::with_capacity(row.len());
            for cell in row {
                let Cell::Cited { text, citations } = cell else {
                    stored.push(SavedCell::Missing("not_reported".into()));
                    continue;
                };
                if text.trim().is_empty()
                    || text.contains("[S")
                    || !(1..=10).contains(&citations.len())
                {
                    return Err(invalid());
                }
                let mut markers = Vec::with_capacity(citations.len());
                for source in citations {
                    let marker = source.marker.clone();
                    if source.paper_id != Some(paper)
                        || source.passage_id.is_none()
                        || !(1..=10).any(|n| marker == format!("S{n}"))
                        || markers.contains(&marker)
                        || evidence
                            .get(&marker)
                            .is_some_and(|previous| previous != &source)
                    {
                        return Err(invalid());
                    }
                    evidence.insert(marker.clone(), source);
                    markers.push(marker);
                }
                stored.push(SavedCell::Cited { text, markers });
            }
            cells.push(stored);
        }
        Ok(Self {
            rows: table.rows,
            cols: table.cols,
            cells,
            dropped_uncited_cells: table.dropped_uncited_cells,
        })
    }

    fn check_papers(&self, db: &Connection, topic: TopicId) -> Result<(), StoreError> {
        let mut check = db.prepare(
            "SELECT 1 FROM topic_paper t JOIN paper p ON p.id=t.paper_id
             WHERE t.topic_id=?1 AND p.id=?2 AND p.title=?3 AND p.status='ready'",
        )?;
        for paper in &self.rows {
            if !check.exists(params![topic.get(), paper.paper_id.get(), paper.title])? {
                return Err(StoreError::NotFound {
                    entity: "ready paper in this topic",
                });
            }
        }
        Ok(())
    }

    fn restore(json: &str, citations: &[CitationView]) -> Result<ComparisonTable, StoreError> {
        let table: Self = serde_json::from_str(json).map_err(|_| invalid_table())?;
        let mut cells = Vec::with_capacity(table.cells.len());
        for row in table.cells {
            let mut restored = Vec::with_capacity(row.len());
            for cell in row {
                restored.push(match cell {
                    SavedCell::Missing(s) if s == "not_reported" => Cell::NotReported,
                    SavedCell::Cited { text, markers } if !markers.is_empty() => Cell::Cited {
                        text,
                        citations: markers
                            .iter()
                            .map(|id| {
                                citations
                                    .iter()
                                    .find(|c| c.marker == *id)
                                    .cloned()
                                    .ok_or_else(invalid_table)
                            })
                            .collect::<Result<_, _>>()?,
                    },
                    _ => return Err(invalid_table()),
                });
            }
            cells.push(restored);
        }
        Ok(ComparisonTable {
            rows: table.rows,
            cols: table.cols,
            cells,
            dropped_uncited_cells: table.dropped_uncited_cells,
        })
    }
}

// Accept client-supplied citations only when the complete snapshot matches the live source.
fn save_evidence(db: &Connection, note: i64, c: &CitationView) -> Result<(), StoreError> {
    let inserted=db.execute(
        "INSERT INTO citation(note_id,marker,passage_id,snapshot_paper_title,snapshot_page,snapshot_quote)
         SELECT ?1,?2,s.id,?7,?3,?4 FROM passage s JOIN paper p ON p.id=s.paper_id
         WHERE s.id=?5 AND p.id=?6 AND substr(p.title,1,1024)=?7
         AND s.in_references=0 AND substr(s.text,1,300)=?4
         AND CASE WHEN s.page_start=s.page_end THEN CAST(s.page_start AS TEXT)
                  ELSE s.page_start || '–' || s.page_end END = ?3",
        params![note,c.marker,c.page,c.quote,c.passage_id.map(PassageId::get),c.paper_id.map(PaperId::get),c.paper_title]
    )?;
    if inserted == 0 {
        return Err(StoreError::NotFound {
            entity: "cited passage",
        });
    }
    Ok(())
}
