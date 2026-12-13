//! Persisted graph. A rebuild runs in one transaction on the database worker.
//! Overrides are keyed by endpoints rather than transient connection IDs.
use crate::{
    db::{Db, StoreError},
    passages::{Passage, read_passage},
    references::{Reference, read_reference},
    timestamp,
};
use domain::{
    dto::{ConnectionDetail, ConnectionEvidence, GraphEdge, GraphNode, GraphView, PaperRef},
    enums::{ConnectionKind, ConnectionOverrideAction, ReferenceMatchMethod},
    ids::{ConnectionId, PaperId, PassageId, ReferenceId, TopicId},
    values::ConnectionLabel,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;

/// Matching fields in publication order. Identifiers are already canonical.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub id: PaperId,
    pub title: String,
    pub first_author: Option<String>,
    pub year: Option<i32>,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub openalex_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ConnectionRepo {
    db: Db,
}

fn invalid() -> StoreError {
    StoreError::Corrupt {
        what: "invalid graph data".into(),
    }
}
fn changed(n: usize, entity: &'static str) -> Result<(), StoreError> {
    if n == 0 {
        Err(StoreError::NotFound { entity })
    } else {
        Ok(())
    }
}
fn edge(r: &Row<'_>) -> Result<GraphEdge, StoreError> {
    Ok(GraphEdge {
        id: ConnectionId::new(r.get("id")?),
        kind: r.get::<_, String>("kind")?.parse().map_err(|_| invalid())?,
        from: PaperId::new(r.get("paper_a")?),
        to: PaperId::new(r.get("paper_b")?),
        directed: r.get("directed")?,
        label: r
            .get::<_, String>("label")?
            .parse()
            .map_err(|_| invalid())?,
        origin: r
            .get::<_, String>("origin")?
            .parse()
            .map_err(|_| invalid())?,
    })
}

fn edges(db: &Connection, topic: TopicId, suppressed: bool) -> Result<Vec<GraphEdge>, StoreError> {
    db.prepare(
        "SELECT c.* FROM connection c LEFT JOIN connection_override o
        USING(topic_id,kind,paper_a,paper_b)
        WHERE c.topic_id=? AND (o.action IS NOT NULL)=? ORDER BY c.id",
    )?
    .query_and_then(params![topic.get(), suppressed], edge)?
    .collect()
}

// The link description uses S1 for the first endpoint and S2 for the second.
// A paper can be reprocessed between generation and display, even before a rebuild.
fn valid_sources(
    db: &Connection,
    a: PaperId,
    b: PaperId,
    passages: &[PassageId],
) -> Result<bool, StoreError> {
    let [first, second] = passages else {
        return Ok(false);
    };
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM passage WHERE id=? AND paper_id=? AND in_references=0)
            AND EXISTS(SELECT 1 FROM passage WHERE id=? AND paper_id=? AND in_references=0)",
        params![first.get(), a.get(), second.get(), b.get()],
        |row| row.get(0),
    )?)
}

fn view(db: &Connection, topic: TopicId) -> Result<GraphView, StoreError> {
    let similarity_threshold = db
        .query_row(
            "SELECT similarity_threshold FROM topic WHERE id=?",
            [topic.get()],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(StoreError::NotFound { entity: "topic" })?;
    let edges = edges(db, topic, false)?;
    let mut degrees = HashMap::<_, u32>::new();
    for e in &edges {
        for id in [e.from, e.to] {
            let degree = degrees.entry(id).or_default();
            *degree = degree.saturating_add(1);
        }
    }
    let nodes = db
        .prepare(
            "SELECT p.id,p.title,p.year,p.status,l.x,l.y,l.pinned
        FROM topic_paper tp JOIN paper p ON p.id=tp.paper_id
        LEFT JOIN graph_layout l USING(topic_id,paper_id) WHERE tp.topic_id=? ORDER BY p.id",
        )?
        .query_and_then([topic.get()], |r| -> Result<_, StoreError> {
            let paper_id = PaperId::new(r.get(0)?);
            Ok(GraphNode {
                paper_id,
                title: r.get(1)?,
                year: r.get(2)?,
                degree: degrees.get(&paper_id).copied().unwrap_or_default(),
                status: r.get::<_, String>(3)?.parse().map_err(|_| invalid())?,
                x: r.get::<_, Option<f64>>(4)?.unwrap_or_default(),
                y: r.get::<_, Option<f64>>(5)?.unwrap_or_default(),
                pinned: r.get::<_, Option<bool>>(6)?.unwrap_or_default(),
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(GraphView {
        nodes,
        edges,
        similarity_threshold,
    })
}

impl ConnectionRepo {
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }
    /// Detect papers added before graph processing or interrupted before layout.
    ///
    /// # Errors
    /// Returns a storage error if the membership query fails.
    pub async fn needs_layout(&self, topic: TopicId) -> Result<bool, StoreError> {
        self.db
            .call(move |db| {
                Ok(db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM topic_paper tp
                     LEFT JOIN graph_layout l USING(topic_id,paper_id)
                     WHERE tp.topic_id=? AND l.paper_id IS NULL)",
                    [topic.get()],
                    |row| row.get(0),
                )?)
            })
            .await
    }
    /// Visible edges and positions, including isolated papers.
    pub async fn view(&self, topic: TopicId) -> Result<GraphView, StoreError> {
        self.db.call(move |db| view(db, topic)).await
    }
    /// Hidden and removed connections that can be restored.
    pub async fn suppressed(&self, topic: TopicId) -> Result<Vec<GraphEdge>, StoreError> {
        self.db.call(move |db| edges(db, topic, true)).await
    }
    /// Insert a manual link only when both endpoints belong to this topic.
    pub async fn add(
        &self,
        topic: TopicId,
        from: PaperId,
        to: PaperId,
        label: ConnectionLabel,
        note: Option<String>,
        directed: bool,
    ) -> Result<ConnectionId, StoreError> {
        self.db.call(move|db|{
            changed(db.execute("INSERT INTO connection(topic_id,kind,paper_a,paper_b,directed,label,note,origin,created_at)
            SELECT ?1,'manual',?2,?3,?4,?5,?6,'manual',?7 WHERE
            (SELECT count(*) FROM topic_paper WHERE topic_id=?1 AND paper_id IN (?2,?3))=2",
            params![topic.get(),from.get(),to.get(),directed,label.as_str(),note,timestamp::encode(OffsetDateTime::now_utc())?])?,"topic papers")?;
            Ok(ConnectionId::new(db.last_insert_rowid()))
        }).await
    }
    pub async fn update(
        &self,
        id: ConnectionId,
        label: ConnectionLabel,
        note: Option<String>,
        directed: bool,
    ) -> Result<(), StoreError> {
        self.db.call(move|db|changed(db.execute("UPDATE connection SET label=?,note=?,directed=? WHERE id=? AND origin='manual'",
            params![label.as_str(),note,directed,id.get()])?,"manual connection")).await
    }
    pub async fn delete(&self, id: ConnectionId) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                changed(
                    db.execute(
                        "DELETE FROM connection WHERE id=? AND origin='manual'",
                        [id.get()],
                    )?,
                    "manual connection",
                )
            })
            .await
    }
    /// A missing action restores an automatic edge.
    pub async fn set_override(
        &self,
        id: ConnectionId,
        action: Option<ConnectionOverrideAction>,
    ) -> Result<(), StoreError> {
        self.db.call(move|db|{
            if let Some(action)=action{
                changed(db.execute("INSERT INTO connection_override(topic_id,kind,paper_a,paper_b,action)
                    SELECT topic_id,kind,paper_a,paper_b,? FROM connection WHERE id=? AND origin='auto'
                    ON CONFLICT(topic_id,kind,paper_a,paper_b) DO UPDATE SET action=excluded.action",params![action.as_str(),id.get()])?,"automatic connection")
            }else{
                changed(db.execute("DELETE FROM connection_override WHERE (topic_id,kind,paper_a,paper_b)=
                    (SELECT topic_id,kind,paper_a,paper_b FROM connection WHERE id=? AND origin='auto')",[id.get()])?,"connection override")
            }
        }).await
    }
    pub async fn pin(
        &self,
        topic: TopicId,
        paper: PaperId,
        position: Option<(f64, f64)>,
    ) -> Result<(), StoreError> {
        self.db.call(move|db|{
            let n=if let Some((x,y))=position{
                if !x.is_finite()||!y.is_finite(){return Err(invalid())}
                db.execute("INSERT INTO graph_layout(topic_id,paper_id,x,y,pinned)
                    SELECT topic_id,paper_id,?3,?4,1 FROM topic_paper WHERE topic_id=?1 AND paper_id=?2
                    ON CONFLICT(topic_id,paper_id) DO UPDATE SET x=excluded.x,y=excluded.y,pinned=1",
                    params![topic.get(),paper.get(),x,y])?
            }else{
                db.execute("UPDATE graph_layout SET pinned=0 WHERE topic_id=? AND paper_id=? AND (topic_id,paper_id) IN (SELECT topic_id,paper_id FROM topic_paper)",params![topic.get(),paper.get()])?
            };
            changed(n,"topic paper")
        }).await
    }
    /// Returns evidence and both endpoints in connection order.
    pub async fn detail(
        &self,
        id: ConnectionId,
    ) -> Result<(TopicId, ConnectionDetail), StoreError> {
        self.db
            .call(move |db| {
                let mut stmt = db.prepare(
                    "SELECT c.*,a.title AS first,b.title AS second FROM connection c
                JOIN paper a ON c.paper_a=a.id JOIN paper b ON c.paper_b=b.id WHERE c.id=?",
                )?;
                let mut rows = stmt.query([id.get()])?;
                let row = rows.next()?.ok_or(StoreError::NotFound {
                    entity: "connection",
                })?;
                let e = edge(row)?;
                let mut evidence = if e.kind == ConnectionKind::Manual {
                    ConnectionEvidence::Manual {
                        note: row.get("note")?,
                    }
                } else {
                    serde_json::from_str(&row.get::<_, String>("evidence")?)
                        .map_err(|_| invalid())?
                };
                if let ConnectionEvidence::Similar {
                    description,
                    cited_passage_ids,
                    ..
                } = &mut evidence
                    && description.is_some()
                    && !valid_sources(db, e.from, e.to, cited_passage_ids)?
                {
                    *description = None;
                    cited_passage_ids.clear();
                }
                Ok((
                    TopicId::new(row.get("topic_id")?),
                    ConnectionDetail {
                        evidence,
                        papers: [
                            PaperRef {
                                paper_id: e.from,
                                title: row.get("first")?,
                            },
                            PaperRef {
                                paper_id: e.to,
                                title: row.get("second")?,
                            },
                        ],
                    },
                ))
            })
            .await
    }
    /// Ignore stale model responses when an endpoint changed during generation.
    pub async fn cache_description(
        &self,
        id: ConnectionId,
        detail: ConnectionDetail,
    ) -> Result<(), StoreError> {
        self.db.call(move|db|{
            let ConnectionEvidence::Similar{score,cited_passage_ids,..}=&detail.evidence else{return Err(invalid())};
            let [a,b]=detail.papers;
            let tx=db.transaction()?;
            if !valid_sources(&tx, a.paper_id, b.paper_id, cited_passage_ids)? {
                return Err(StoreError::NotFound{entity:"passage"})
            }
            let json=serde_json::to_string(&detail.evidence).map_err(|_|invalid())?;
            changed(tx.execute("UPDATE connection SET evidence=? WHERE id=? AND paper_a=? AND paper_b=? AND score=? AND kind='similar'",
                params![json,id.get(),a.paper_id.get(),b.paper_id.get(),score])?,"similarity connection")?;
            tx.commit()?;
            Ok(())
        }).await
    }

    /// Run the graph algorithm on the blocking SQLite worker. Publish matches, links
    /// and positions together so a newer membership change cannot be overwritten.
    pub async fn rebuild(
        &self,
        topic: TopicId,
        compute: impl FnOnce(&mut GraphUpdate<'_>) -> Result<(), StoreError> + Send + 'static,
    ) -> Result<(), StoreError> {
        self.db
            .call(move |db| {
                let tx = db.transaction()?;
                let mut update = GraphUpdate {
                    db: &tx,
                    topic,
                    retained: HashSet::new(),
                    now: timestamp::encode(OffsetDateTime::now_utc())?,
                };
                compute(&mut update)?;
                tx.commit()?;
                Ok(())
            })
            .await
    }
}

/// Transactional interface for graph computation. Load one paper at a time.
pub struct GraphUpdate<'a> {
    db: &'a Connection,
    topic: TopicId,
    retained: HashSet<i64>,
    now: String,
}

impl GraphUpdate<'_> {
    pub fn candidates(&self) -> Result<Vec<Candidate>, StoreError> {
        Ok(self
            .db
            .prepare(
                "SELECT p.id,p.title,p.year,p.doi,p.arxiv_id,p.openalex_id,a.normalized_name
            FROM topic_paper tp JOIN paper p ON tp.paper_id=p.id
            LEFT JOIN paper_author pa ON pa.paper_id=p.id AND pa.position=0
            LEFT JOIN author a ON a.id=pa.author_id WHERE tp.topic_id=? ORDER BY p.id",
            )?
            .query_map([self.topic.get()], |r| {
                Ok(Candidate {
                    id: PaperId::new(r.get(0)?),
                    title: r.get(1)?,
                    year: r.get(2)?,
                    doi: r.get(3)?,
                    arxiv_id: r.get(4)?,
                    openalex_id: r.get(5)?,
                    first_author: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }
    pub fn references(&self, id: PaperId) -> Result<Vec<Reference>, StoreError> {
        self.db
            .prepare("SELECT * FROM reference WHERE citing_paper_id=? ORDER BY ordinal")?
            .query_and_then([id.get()], read_reference)?
            .collect()
    }
    pub fn passages(&self, id: PaperId) -> Result<Vec<Passage>, StoreError> {
        self.db
            .prepare("SELECT * FROM passage WHERE paper_id=? AND in_references=0 ORDER BY ordinal")?
            .query_and_then([id.get()], read_passage)?
            .collect()
    }
    /// Keep a match in a different topic when the target isn't a member here.
    pub fn record_match(
        &self,
        id: ReferenceId,
        target: Option<(PaperId, ReferenceMatchMethod)>,
    ) -> Result<(), StoreError> {
        let (paper, method) = target.map_or((None, ReferenceMatchMethod::None), |(id, m)| {
            (Some(id.get()), m)
        });
        self.db.execute("UPDATE reference SET matched_paper_id=?1,match_method=?2 WHERE id=?3 AND
            (?1 IS NOT NULL OR matched_paper_id IN (SELECT paper_id FROM topic_paper WHERE topic_id=?4)
             OR NOT EXISTS(SELECT 1 FROM topic_paper a JOIN topic_paper b USING(topic_id)
                WHERE a.paper_id=reference.citing_paper_id AND b.paper_id=reference.matched_paper_id))",
            params![paper,method.as_str(),id.get(),self.topic.get()])?;
        Ok(())
    }
    /// Stable IDs preserve selections. Keep descriptions only when their passages still exist.
    pub fn automatic(
        &mut self,
        a: PaperId,
        b: PaperId,
        evidence: ConnectionEvidence,
    ) -> Result<(), StoreError> {
        let (kind, score) = match evidence {
            ConnectionEvidence::Cites { .. } => ("cites", None),
            ConnectionEvidence::Similar { score, .. } => ("similar", Some(score)),
            _ => return Err(invalid()),
        };
        let json = serde_json::to_string(&evidence).map_err(|_| invalid())?;
        let id=self.db.query_row("INSERT INTO connection(topic_id,kind,paper_a,paper_b,directed,label,origin,evidence,score,created_at)
            VALUES(?1,?2,?3,?4,?5,?2,'auto',?6,?7,?8)
            ON CONFLICT(topic_id,kind,paper_a,paper_b) DO UPDATE SET score=excluded.score,
            evidence=CASE WHEN excluded.kind='similar' AND connection.score=excluded.score
            AND NOT EXISTS(SELECT 1 FROM json_each(connection.evidence,'$.Similar.cited_passage_ids') j
                WHERE NOT EXISTS(SELECT 1 FROM passage WHERE id=j.value AND paper_id IN (?3,?4)))
            THEN connection.evidence ELSE excluded.evidence END RETURNING id",
            params![self.topic.get(),kind,a.get(),b.get(),kind=="cites",json,score,self.now],|r|r.get(0))?;
        self.retained.insert(id);
        Ok(())
    }
    pub fn threshold(&self) -> Result<f64, StoreError> {
        self.db
            .query_row(
                "SELECT similarity_threshold FROM topic WHERE id=?",
                [self.topic.get()],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(StoreError::NotFound { entity: "topic" })
    }
    /// Drop obsolete automatic links and return just the visible graph for layout.
    pub fn finish(&self) -> Result<GraphView, StoreError> {
        let automatic = self
            .db
            .prepare("SELECT id FROM connection WHERE topic_id=? AND origin='auto'")?
            .query_map([self.topic.get()], |r| r.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for id in automatic {
            if !self.retained.contains(&id) {
                self.db.execute("DELETE FROM connection WHERE id=?", [id])?;
            }
        }
        self.db.execute("DELETE FROM graph_layout WHERE topic_id=?1 AND paper_id NOT IN (SELECT paper_id FROM topic_paper WHERE topic_id=?1)",[self.topic.get()])?;
        view(self.db, self.topic)
    }
    pub fn save_layout(&self, nodes: &[GraphNode]) -> Result<(), StoreError> {
        let mut stmt = self.db.prepare(
            "INSERT INTO graph_layout(topic_id,paper_id,x,y) VALUES(?,?,?,?)
            ON CONFLICT(topic_id,paper_id) DO UPDATE SET x=excluded.x,y=excluded.y WHERE pinned=0",
        )?;
        for n in nodes {
            stmt.execute(params![self.topic.get(), n.paper_id.get(), n.x, n.y])?;
        }
        Ok(())
    }
}
