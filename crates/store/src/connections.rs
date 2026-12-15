//! Persisted graph. A rebuild runs in one transaction on the database worker.
//! Overrides are keyed by endpoints rather than transient connection IDs.
use crate::{
    db::{Db, StoreError},
    passages::{Passage, current_citation, live_body_source, read_passage},
    references::{Reference, read_reference},
    timestamp,
};
use domain::{
    dto::{
        CitationView, ConnectionDetail, ConnectionEvidence, GraphEdge, GraphEdgeIdentity,
        GraphNode, GraphView, PaperRef, SharedReferenceMatch, SharedReferencePage,
        SharedReferenceWitness,
    },
    enums::{ConnectionKind, ConnectionOverrideAction, ReferenceMatchMethod},
    ids::{ConnectionId, PaperId, PassageId, ReferenceId, TopicId},
    values::ConnectionLabel,
};
use rusqlite::{Connection, OptionalExtension, Row, Statement, params};
use std::collections::{HashMap, HashSet};
use time::OffsetDateTime;

const CONNECTION_NOT_FOUND: StoreError = StoreError::NotFound {
    entity: "connection",
};
const GRAPH_REFRESH_REQUIRED: StoreError = StoreError::NotFound {
    entity: "current graph evidence",
};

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
    let kind = r.get::<_, String>("kind")?.parse().map_err(|_| invalid())?;
    let shared_work_count = if kind == ConnectionKind::SharedReferences {
        match decode_evidence(r)? {
            ConnectionEvidence::SharedReferences { work_count } if work_count > 0 => {
                Some(work_count)
            }
            _ => return Err(invalid()),
        }
    } else {
        None
    };
    Ok(GraphEdge {
        id: ConnectionId::new(r.get("id")?),
        kind,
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
        shared_work_count,
    })
}

fn decode_evidence(row: &Row<'_>) -> Result<ConnectionEvidence, StoreError> {
    serde_json::from_str(&row.get::<_, String>("evidence")?).map_err(|_| invalid())
}

pub(crate) fn mark_paper_graph_dirty(db: &Connection, paper: PaperId) -> Result<(), StoreError> {
    db.execute(
        "UPDATE topic SET graph_refresh_flag=1 WHERE graph_refresh_flag=0 AND id IN
            (SELECT topic_id FROM topic_paper WHERE paper_id=?1)",
        [paper.get()],
    )?;
    Ok(())
}

pub(crate) fn invalidate_passage_evidence(
    db: &Connection,
    paper: PaperId,
) -> Result<(), StoreError> {
    // A batch may clear the largest row ID. Invalidate generated text before another
    // batch can reuse that ID, even if a graph rebuild has not happened in between.
    db.execute(
        "UPDATE connection SET evidence=json_set(evidence,'$.Similar.description',NULL,
            '$.Similar.cited_passage_ids',json('[]'))
         WHERE topic_id IN (SELECT topic_id FROM topic_paper WHERE paper_id=?1)
             AND kind='similar' AND (paper_a=?1 OR paper_b=?1)
             AND json_extract(evidence,'$.Similar.description') IS NOT NULL",
        [paper.get()],
    )?;
    db.execute(
        "UPDATE connection SET evidence=json_set(evidence,'$.Cites.citing_passage_id',NULL,
            '$.Cites.citing_sentence',NULL)
         WHERE topic_id IN (SELECT topic_id FROM topic_paper WHERE paper_id=?1)
             AND kind='cites' AND paper_a=?1
             AND json_extract(evidence,'$.Cites.citing_passage_id') IS NOT NULL",
        [paper.get()],
    )?;
    Ok(())
}

fn needs_refresh(db: &Connection, topic: TopicId) -> Result<bool, StoreError> {
    db.query_row(
        "SELECT graph_refresh_flag FROM topic WHERE id=?",
        [topic.get()],
        |row| row.get(0),
    )
    .optional()?
    .ok_or(StoreError::NotFound { entity: "topic" })
}

fn read_witness(row: &Row<'_>, base: usize) -> Result<SharedReferenceWitness, StoreError> {
    Ok(SharedReferenceWitness {
        reference_id: ReferenceId::new(row.get(base)?),
        ordinal: row.get(base + 1)?,
        raw_text: row.get(base + 2)?,
        source: row
            .get::<_, String>(base + 3)?
            .parse()
            .map_err(|_| invalid())?,
    })
}

fn scoped_edge(db: &Connection, expected: GraphEdgeIdentity) -> Result<GraphEdge, StoreError> {
    let mut statement = db.prepare(
        "SELECT c.* FROM connection c LEFT JOIN connection_override o
            USING(topic_id,kind,paper_a,paper_b)
         WHERE c.id=?1 AND c.topic_id=?2 AND c.kind=?3 AND c.paper_a=?4 AND c.paper_b=?5
             AND o.action IS NULL",
    )?;
    let mut rows = statement.query(params![
        expected.connection_id.get(),
        expected.topic_id.get(),
        expected.kind.as_str(),
        expected.from.get(),
        expected.to.get()
    ])?;
    let edge = edge(rows.next()?.ok_or(CONNECTION_NOT_FOUND)?)?;
    if edge.kind != ConnectionKind::Manual && needs_refresh(db, expected.topic_id)? {
        return Err(GRAPH_REFRESH_REQUIRED);
    }
    Ok(edge)
}

fn read_detail(
    db: &Connection,
    id: ConnectionId,
) -> Result<(TopicId, ConnectionDetail), StoreError> {
    let mut statement = db.prepare(
        "SELECT c.*,a.title AS first,b.title AS second FROM connection c
         JOIN paper a ON c.paper_a=a.id JOIN paper b ON c.paper_b=b.id WHERE c.id=?",
    )?;
    let mut rows = statement.query([id.get()])?;
    let row = rows.next()?.ok_or(CONNECTION_NOT_FOUND)?;
    let e = edge(row)?;
    let topic = TopicId::new(row.get("topic_id")?);
    let mut evidence = if e.kind == ConnectionKind::Manual {
        ConnectionEvidence::Manual {
            note: row.get("note")?,
        }
    } else {
        decode_evidence(row)?
    };
    let mut reference = None;
    match &mut evidence {
        ConnectionEvidence::Cites {
            reference_id,
            citing_sentence,
            citing_passage_id,
        } => {
            // The current graph snapshot already matched this reference in this topic.
            // The reference's global cached match may refer to another topic.
            if !needs_refresh(db, topic)? {
                let mut entries = db.prepare(
                    "SELECT id,ordinal,raw_text,source FROM reference WHERE id=? AND citing_paper_id=?",
                )?;
                let mut entries = entries.query(params![reference_id.get(), e.from.get()])?;
                reference = entries
                    .next()?
                    .map(|row| read_witness(row, 0))
                    .transpose()?;
            }
            let current = if let (Some(passage), Some(sentence)) =
                (*citing_passage_id, citing_sentence.as_deref())
            {
                reference.is_some() && current_citing_text(db, topic, e.from, passage, sentence)?
            } else {
                false
            };
            if !current {
                *citing_sentence = None;
                *citing_passage_id = None;
            }
        }
        ConnectionEvidence::Similar {
            description,
            cited_passage_ids,
            ..
        } if description.is_some()
            && (needs_refresh(db, topic)?
                || !valid_sources(db, topic, e.from, e.to, cited_passage_ids)?) =>
        {
            *description = None;
            cited_passage_ids.clear();
        }
        _ => {}
    }
    Ok((
        topic,
        ConnectionDetail {
            evidence,
            reference,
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
}

fn current_citing_text(
    db: &Connection,
    topic: TopicId,
    paper: PaperId,
    passage: PassageId,
    sentence: &str,
) -> Result<bool, StoreError> {
    Ok(!sentence.is_empty()
        && live_body_source(db, topic, paper, passage)?
            .is_some_and(|(_, _, text)| text.contains(sentence)))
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
    topic: TopicId,
    a: PaperId,
    b: PaperId,
    passages: &[PassageId],
) -> Result<bool, StoreError> {
    let [first, second] = passages else {
        return Ok(false);
    };
    Ok(live_body_source(db, topic, a, *first)?.is_some()
        && live_body_source(db, topic, b, *second)?.is_some())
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
    /// Checks whether automatic edges need rebuilding before inspection.
    ///
    /// # Errors
    /// Returns a storage error if the topic or its refresh state cannot be read.
    pub async fn needs_refresh(&self, topic: TopicId) -> Result<bool, StoreError> {
        self.db.call(move |db| needs_refresh(db, topic)).await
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
                let tx = db.transaction()?;
                read_detail(&tx, id)
            })
            .await
    }

    /// Reads the evidence for the current, visible edge selected by the user.
    ///
    /// # Errors
    /// Returns an error for stale, suppressed, unrelated or unreadable connections.
    pub async fn detail_scoped(
        &self,
        expected: GraphEdgeIdentity,
    ) -> Result<ConnectionDetail, StoreError> {
        self.db
            .call(move |db| {
                let tx = db.transaction()?;
                scoped_edge(&tx, expected)?;
                Ok(read_detail(&tx, expected.connection_id)?.1)
            })
            .await
    }

    /// Reads one page of current paired bibliography entries for the selected edge.
    ///
    /// # Errors
    /// Returns an error for an invalid page size or a stale, suppressed, unrelated or unreadable edge.
    pub async fn shared_references(
        &self,
        expected: GraphEdgeIdentity,
        offset: u32,
        limit: Option<u32>,
    ) -> Result<SharedReferencePage, StoreError> {
        let limit = limit.unwrap_or(20);
        if !(1..=50).contains(&limit) {
            return Err(invalid());
        }
        self.db
            .call(move |db| {
                let tx = db.transaction()?;
                let edge = scoped_edge(&tx, expected)?;
                let work_count = edge.shared_work_count.ok_or(CONNECTION_NOT_FOUND)?;
                let matches = tx.prepare(
                    "SELECT a.work_key,ar.id,ar.ordinal,ar.raw_text,ar.source,
                            br.id,br.ordinal,br.raw_text,br.source
                     FROM topic_reference_work a JOIN topic_reference_work b USING(topic_id,work_key)
                     JOIN reference ar ON ar.id=a.reference_id AND ar.citing_paper_id=a.paper_id
                     JOIN reference br ON br.id=b.reference_id AND br.citing_paper_id=b.paper_id
                     WHERE a.topic_id=? AND a.paper_id=? AND b.paper_id=?
                     ORDER BY a.work_key LIMIT ? OFFSET ?",
                )?.query_and_then(
                    params![expected.topic_id.get(), edge.from.get(), edge.to.get(), limit, offset],
                    |row| -> Result<_, StoreError> {
                        Ok(SharedReferenceMatch {
                            work_key: row.get(0)?,
                            entries: [read_witness(row, 1)?, read_witness(row, 5)?],
                        })
                    },
                )?.collect::<Result<Vec<_>, _>>()?;
                let expected_count = work_count.saturating_sub(offset).min(limit);
                if u32::try_from(matches.len()) != Ok(expected_count) {
                    return Err(GRAPH_REFRESH_REQUIRED);
                }
                let next = offset.saturating_add(expected_count);
                Ok(SharedReferencePage {
                    work_count,
                    matches,
                    next_offset: (next < work_count).then_some(next),
                })
            })
            .await
    }
    /// Caches generated text only if the selected edge and all cited passages are still current.
    ///
    /// # Errors
    /// Returns a storage error or not-found if the evidence was superseded during generation.
    pub async fn cache_description_scoped(
        &self,
        expected: GraphEdgeIdentity,
        detail: ConnectionDetail,
        citations: &[CitationView],
    ) -> Result<(), StoreError> {
        let citations = citations.to_vec();
        self.db
            .call(move |db| {
                let tx = db.transaction()?;
                let edge = scoped_edge(&tx, expected)?;
                let ConnectionEvidence::Similar {
                    score,
                    cited_passage_ids,
                    ..
                } = &detail.evidence
                else {
                    return Err(invalid());
                };
                let [first, second] = cited_passage_ids.as_slice() else {
                    return Err(invalid());
                };
                for (paper, passage) in [(edge.from, first), (edge.to, second)] {
                    let citation = citations.iter().find(|citation| {
                        citation.paper_id == Some(paper) && citation.passage_id == Some(*passage)
                    });
                    let Some(citation) = citation else {
                        return Err(StoreError::NotFound { entity: "passage" });
                    };
                    if !current_citation(&tx, expected.topic_id, citation)? {
                        return Err(StoreError::NotFound { entity: "passage" });
                    }
                }
                let evidence = serde_json::to_string(&detail.evidence).map_err(|_| invalid())?;
                changed(
                    tx.execute(
                        "UPDATE connection SET evidence=?1
                         WHERE id=?2 AND kind='similar' AND score=?3",
                        params![evidence, edge.id.get(), score],
                    )?,
                    "similarity connection",
                )?;
                tx.commit()?;
                Ok(())
            })
            .await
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
                compute(&mut GraphUpdate {
                    db: &tx,
                    upsert_automatic: tx.prepare(UPSERT_AUTOMATIC)?,
                    topic,
                    retained: HashSet::new(),
                    now: timestamp::encode(OffsetDateTime::now_utc())?,
                })?;
                changed(
                    tx.execute(
                        "UPDATE topic SET graph_refresh_flag=0 WHERE id=?",
                        [topic.get()],
                    )?,
                    "topic",
                )?;
                tx.commit()?;
                Ok(())
            })
            .await
    }
}

const UPSERT_AUTOMATIC: &str = "INSERT INTO connection
    (topic_id,kind,paper_a,paper_b,directed,label,origin,evidence,score,created_at)
    VALUES(?1,?2,?3,?4,?5,?9,'auto',?6,?7,?8)
    ON CONFLICT(topic_id,kind,paper_a,paper_b) DO UPDATE SET score=excluded.score,
    evidence=CASE WHEN excluded.kind='similar' AND connection.score=excluded.score
        AND NOT EXISTS(SELECT 1 FROM json_each(connection.evidence,'$.Similar.cited_passage_ids') j
            WHERE NOT EXISTS(SELECT 1 FROM passage WHERE id=j.value AND paper_id IN (?3,?4)))
        THEN connection.evidence ELSE excluded.evidence END RETURNING id";

/// Transactional interface for graph computation. Load one paper at a time.
pub struct GraphUpdate<'a> {
    db: &'a Connection,
    upsert_automatic: Statement<'a>,
    topic: TopicId,
    retained: HashSet<i64>,
    now: String,
}

impl GraphUpdate<'_> {
    /// Publishes the current topic's canonical bibliography witnesses in this rebuild.
    ///
    /// # Errors
    /// Returns a storage error if the replacement cannot be persisted.
    pub fn replace_reference_works(
        &self,
        witnesses: &[(PaperId, String, ReferenceId)],
    ) -> Result<(), StoreError> {
        self.db.execute(
            "DELETE FROM topic_reference_work WHERE topic_id=?",
            [self.topic.get()],
        )?;
        let mut statement = self.db.prepare(
            "INSERT INTO topic_reference_work (topic_id,paper_id,work_key,reference_id)
             VALUES (?,?,?,?)",
        )?;
        for (paper, work_key, reference) in witnesses {
            statement.execute(params![
                self.topic.get(),
                paper.get(),
                work_key,
                reference.get()
            ])?;
        }
        Ok(())
    }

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
            .prepare("SELECT * FROM passage WHERE paper_id=?1 AND in_references=0 AND section IS NOT ?2 ORDER BY ordinal")?
            .query_and_then(params![id.get(), domain::dto::IMAGE_REGION_SECTION], read_passage)?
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
            ConnectionEvidence::SharedReferences { .. } => ("shared_references", None),
            _ => return Err(invalid()),
        };
        let json = serde_json::to_string(&evidence).map_err(|_| invalid())?;
        let label = if kind == "shared_references" {
            "Shared references"
        } else {
            kind
        };
        let id = self.upsert_automatic.query_row(
            params![
                self.topic.get(),
                kind,
                a.get(),
                b.get(),
                kind == "cites",
                json,
                score,
                self.now,
                label
            ],
            |row| row.get(0),
        )?;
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

/// Ready one-hop sources and verifiable direct-citation contexts for assisted retrieval.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct GraphCandidates {
    /// At most three additional in-scope papers in descending relationship priority.
    pub paper_ids: Vec<PaperId>,
    /// Live citing passages from edges between selected papers and their shortlisted neighbors.
    pub citing_passage_ids: Vec<PassageId>,
}

/// Finds active local graph candidates in the caller's retrieval snapshot.
/// An empty scope means all ready topic papers. The caller distinguishes an empty fixed scope.
///
/// # Errors
/// Returns a storage error if current graph data cannot be read.
pub fn graph_candidates(
    db: &Connection,
    topic: TopicId,
    scope: &[PaperId],
    anchors: &[PaperId],
) -> Result<GraphCandidates, StoreError> {
    if anchors.is_empty() {
        return Ok(GraphCandidates::default());
    }
    match needs_refresh(db, topic) {
        Ok(true) | Err(StoreError::NotFound { .. }) => return Ok(GraphCandidates::default()),
        Ok(false) => {}
        Err(error) => return Err(error),
    }
    let scope = serde_json::to_string(scope).map_err(|_| invalid())?;
    let anchor_ids = serde_json::to_string(anchors).map_err(|_| invalid())?;
    let anchors: HashSet<_> = anchors.iter().copied().collect();
    let mut result = GraphCandidates::default();
    let mut citing = Vec::new();
    let mut statement = db.prepare(
        "WITH eligible(paper_id) AS (
            SELECT tp.paper_id FROM topic_paper tp JOIN paper p ON p.id=tp.paper_id
            WHERE tp.topic_id=?1 AND p.status='ready'
                AND (json_array_length(?2)=0 OR p.id IN (SELECT value FROM json_each(?2)))
                AND EXISTS(SELECT 1 FROM passage
                    WHERE paper_id=p.id AND in_references=0 AND length(text)>0)
         )
         SELECT c.paper_a,c.paper_b,CASE WHEN c.kind='cites' THEN c.evidence END
         FROM connection c
         JOIN eligible a ON a.paper_id=c.paper_a
         JOIN eligible b ON b.paper_id=c.paper_b
         LEFT JOIN connection_override o USING(topic_id,kind,paper_a,paper_b)
         WHERE c.topic_id=?1 AND c.origin='auto' AND o.action IS NULL AND
             (c.paper_a IN (SELECT value FROM json_each(?3))
               OR c.paper_b IN (SELECT value FROM json_each(?3)))
         ORDER BY CASE c.kind WHEN 'cites' THEN 0 WHEN 'shared_references' THEN 1 ELSE 2 END,
             json_extract(c.evidence,'$.SharedReferences.work_count') DESC,
             c.score DESC,c.paper_a,c.paper_b",
    )?;
    let mut rows = statement.query(params![topic.get(), scope, anchor_ids])?;
    while let Some(row) = rows.next()? {
        let from = PaperId::new(row.get(0)?);
        let to = PaperId::new(row.get(1)?);
        let neighbor = if anchors.contains(&from) { to } else { from };
        if !anchors.contains(&neighbor)
            && !result.paper_ids.contains(&neighbor)
            && result.paper_ids.len() < 3
        {
            result.paper_ids.push(neighbor);
        }
        if (anchors.contains(&neighbor) || result.paper_ids.contains(&neighbor))
            && let Some(evidence) = row.get::<_, Option<String>>(2)?
        {
            citing.push((from, evidence));
        }
    }
    let mut reference_owner =
        db.prepare("SELECT 1 FROM reference WHERE id=? AND citing_paper_id=?")?;
    for (paper, evidence) in citing {
        let ConnectionEvidence::Cites {
            reference_id,
            citing_passage_id: Some(passage),
            citing_sentence: Some(sentence),
        } = serde_json::from_str(&evidence).map_err(|_| invalid())?
        else {
            continue;
        };
        if !result.citing_passage_ids.contains(&passage)
            && reference_owner.exists(params![reference_id.get(), paper.get()])?
            && current_citing_text(db, topic, paper, passage, &sentence)?
        {
            result.citing_passage_ids.push(passage);
        }
    }
    Ok(result)
}
