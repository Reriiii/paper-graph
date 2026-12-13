//! Topic-scoped keyword and semantic retrieval for grounded answers.

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap},
    sync::Arc,
};

use domain::{
    enums::UsageOperation,
    ids::{PaperId, PassageId, TopicId},
    search::SearchFilter,
    settings::Settings,
};
use llm::traits::{CallContext, Embedder, EmbeddingRequest, check_embeddings};
use rusqlite::{Connection, Row, params, types::ValueRef};
use store::{
    authors::normalize_name,
    db::{Db, StoreError},
    embedding,
};
use thiserror::Error;

/// Candidate limits, fusion parameters and query embedding settings.
#[derive(Debug, Clone)]
pub struct RetrievalConfig {
    /// Maximum number of keyword matches.
    pub fts_k: usize,
    /// Maximum number of semantic matches.
    pub vector_k: usize,
    /// Smoothing constant for reciprocal rank fusion.
    pub rrf_k: usize,
    /// Maximum number of passages returned to the caller.
    pub top_n: usize,
    /// Minimum cosine required in the absence of keyword matches.
    pub refusal_threshold: f64,
    /// Model used to embed the indexed passages and query.
    pub embedding_model: String,
}

impl From<&Settings> for RetrievalConfig {
    fn from(settings: &Settings) -> Self {
        Self {
            fts_k: 50,
            vector_k: 50,
            rrf_k: 60,
            top_n: usize::try_from(settings.retrieval.passages_per_answer).unwrap_or(10),
            refusal_threshold: settings.retrieval.refusal_threshold,
            embedding_model: settings.models.embedding_model.clone(),
        }
    }
}

impl Default for RetrievalConfig {
    fn default() -> Self {
        Self::from(&Settings::default())
    }
}

/// Source text, citation location and ranking evidence for one hit.
#[derive(Debug, Clone, PartialEq)]
pub struct RetrievedPassage {
    /// Stable identifier of the source chunk.
    pub passage_id: PassageId,
    /// Paper containing the chunk.
    pub paper_id: PaperId,
    /// Display title of the paper.
    pub paper_title: String,
    /// Publication year when available in the paper metadata.
    pub year: Option<i32>,
    /// First page, starting at one.
    pub page_start: i64,
    /// Last page, inclusive.
    pub page_end: i64,
    /// Section heading if identified.
    pub section: Option<String>,
    /// Untrusted passage contents.
    pub text: String,
    /// Start offset in the extracted paper.
    pub char_start: i64,
    /// End offset in the extracted paper.
    pub char_end: i64,
    /// Reciprocal rank fusion score.
    pub score: f64,
    /// One-based BM25 rank if in the keyword list.
    pub fts_rank: Option<usize>,
    /// One-based cosine rank if in the semantic list.
    pub vector_rank: Option<usize>,
    /// Similarity if in the semantic list.
    pub cosine: Option<f32>,
}

/// Result of the relevance check before generating an answer.
#[derive(Debug, PartialEq)]
pub enum Retrieval {
    /// Passages in descending fused order.
    Hits {
        /// Eligible sources for the answer.
        passages: Vec<RetrievedPassage>,
        /// True when query embedding failed and only keywords were used.
        degraded: bool,
    },
    /// Decline the question without calling the answer model.
    NotRelevant {
        /// Highest semantic similarity, if any usable vectors were found.
        best_cosine: Option<f32>,
    },
}

/// Failures that prevent retrieval.
#[derive(Debug, Error)]
pub enum SearchError {
    /// Query embedding failed and no keyword matches were available.
    #[error("Semantic search is unavailable and no keywords matched. Please try again.")]
    EmbeddingUnavailable,
    /// Reading passages failed.
    #[error("Could not read the indexed passages.")]
    Store(#[from] StoreError),
}

/// Hybrid search over a local notebook (typically thousands of passages for
/// 200 papers). The vector scan visits each eligible embedding once and keeps
/// only the best vector_k candidates in memory.
#[derive(Clone)]
pub struct Retriever {
    db: Db,
    embedder: Arc<dyn Embedder>,
    config: RetrievalConfig,
}

impl Retriever {
    /// Create a retriever using the same embedding model as ingestion.
    #[must_use]
    pub fn new(db: Db, embedder: Arc<dyn Embedder>, config: RetrievalConfig) -> Self {
        Self {
            db,
            embedder,
            config,
        }
    }

    /// Search ready papers in the topic. A nonempty scope narrows topic membership.
    ///
    /// # Errors
    /// Returns a storage error on database failure or an embedding error when
    /// keyword fallback also has no hits.
    pub async fn retrieve(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
    ) -> Result<Retrieval, SearchError> {
        let vector = embed_query(
            self.embedder.as_ref(),
            topic,
            &self.config.embedding_model,
            query,
        )
        .await;
        let degraded = vector.is_none();
        let config = self.config.clone();
        let filter = CandidateFilter::new(topic, scope, None, None);
        let expression = match_expression(query);
        self.db
            .call(move |conn| rank_passages(conn, &filter, &expression, vector.as_deref(), &config))
            .await
            .map_err(SearchError::from)
            .and_then(|ranked| {
                if ranked.relevant(self.config.refusal_threshold) {
                    Ok(Retrieval::Hits {
                        passages: ranked.passages,
                        degraded,
                    })
                } else if degraded {
                    Err(SearchError::EmbeddingUnavailable)
                } else {
                    Ok(Retrieval::NotRelevant {
                        best_cosine: ranked.best_cosine,
                    })
                }
            })
    }
}

pub(crate) async fn embed_query(
    embedder: &dyn Embedder,
    topic: TopicId,
    model: &str,
    query: &str,
) -> Option<Vec<f32>> {
    let request = EmbeddingRequest {
        context: CallContext {
            topic_id: Some(topic),
            operation: UsageOperation::Embed,
            model: model.to_owned(),
        },
        dimensions: embedding::EMBEDDING_DIMS,
        inputs: vec![query.to_owned()],
    };
    let mut response = embedder.embed(&request).await.ok()?;
    check_embeddings(&request, &response).ok()?;
    response
        .embeddings
        .pop()
        .filter(|v| v.iter().all(|x| x.is_finite()))
}

pub(crate) struct CandidateFilter {
    topic: i64,
    paper_ids: String,
    author: Option<String>,
    min_year: Option<i32>,
    max_year: Option<i32>,
}

impl CandidateFilter {
    pub(crate) fn search(topic: TopicId, filter: &SearchFilter) -> Self {
        Self::new(
            topic,
            filter.paper_ids.as_deref().unwrap_or_default(),
            filter.author.as_deref(),
            filter.year_range,
        )
    }

    fn new(
        topic: TopicId,
        scope: &[PaperId],
        author: Option<&str>,
        years: Option<(i32, i32)>,
    ) -> Self {
        // Binding one array of integer IDs avoids SQLite's parameter count limit.
        let ids = scope
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        Self {
            topic: topic.get(),
            paper_ids: format!("[{ids}]"),
            author: author.map(normalize_name).filter(|name| !name.is_empty()),
            min_year: years.map(|(min, _)| min),
            max_year: years.map(|(_, max)| max),
        }
    }
}

pub(crate) struct RankedPassages {
    pub(crate) passages: Vec<RetrievedPassage>,
    pub(crate) best_cosine: Option<f32>,
    has_keywords: bool,
}

impl RankedPassages {
    pub(crate) fn relevant(&self, threshold: f64) -> bool {
        self.has_keywords
            || self
                .best_cosine
                .is_some_and(|score| f64::from(score) >= threshold)
    }
}

pub(crate) fn rank_passages(
    conn: &mut Connection,
    filter: &CandidateFilter,
    expression: &str,
    vector: Option<&[f32]>,
    config: &RetrievalConfig,
) -> Result<RankedPassages, StoreError> {
    let tx = conn.transaction()?;
    let keywords = keyword_hits(&tx, filter, expression, config.fts_k)?;
    let vectors = vector
        .map(|vector| vector_hits(&tx, filter, vector, config.vector_k))
        .transpose()?
        .unwrap_or_default();
    tx.commit()?;
    Ok(RankedPassages {
        best_cosine: vectors.first().map(|hit| hit.cosine),
        has_keywords: !keywords.is_empty(),
        passages: fuse(keywords, vectors, config),
    })
}

fn match_expression(query: &str) -> String {
    const STOP: &[&str] = &[
        "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "how", "in", "is", "it",
        "of", "on", "or", "the", "to", "was", "what", "which", "who", "with",
    ];
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty() && !STOP.iter().any(|w| s.eq_ignore_ascii_case(w)))
        .take(32)
        // Alphanumeric words cannot contain a quote or escape the literal.
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(" OR ")
}

// Both lists use exactly the same eligibility test before limiting the results.
const CANDIDATES: &str = "SELECT p.id, p.paper_id, b.title, b.year, p.page_start, p.page_end,
    p.section, p.text, p.char_start, p.char_end, p.embedding
    FROM passage p JOIN paper b ON b.id=p.paper_id
    JOIN topic_paper t ON t.paper_id=b.id
    WHERE t.topic_id=?1 AND b.status='ready' AND p.in_references=0
    AND (?2='[]' OR b.id IN (SELECT value FROM json_each(?2)))
    AND (?3 IS NULL OR EXISTS (
        SELECT 1 FROM paper_author pa JOIN author a ON a.id=pa.author_id
        WHERE pa.paper_id=b.id AND instr(a.normalized_name, ?3)=1
    ))
    AND (?4 IS NULL OR b.year >= ?4)
    AND (?5 IS NULL OR b.year <= ?5)";

fn read_passage(row: &Row<'_>) -> rusqlite::Result<RetrievedPassage> {
    Ok(RetrievedPassage {
        passage_id: PassageId::new(row.get("id")?),
        paper_id: PaperId::new(row.get("paper_id")?),
        paper_title: row.get("title")?,
        year: row.get("year")?,
        page_start: row.get("page_start")?,
        page_end: row.get("page_end")?,
        section: row.get("section")?,
        text: row.get("text")?,
        char_start: row.get("char_start")?,
        char_end: row.get("char_end")?,
        score: 0.0,
        fts_rank: None,
        vector_rank: None,
        cosine: None,
    })
}

fn keyword_hits(
    conn: &Connection,
    filter: &CandidateFilter,
    expression: &str,
    limit: usize,
) -> rusqlite::Result<Vec<RetrievedPassage>> {
    if expression.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT c.* FROM ({CANDIDATES}) c JOIN passage_fts ON passage_fts.rowid=c.id
        WHERE passage_fts MATCH ?6 ORDER BY bm25(passage_fts), c.id LIMIT ?7"
    );
    conn.prepare(&sql)?
        .query_map(
            params![
                filter.topic,
                filter.paper_ids,
                filter.author,
                filter.min_year,
                filter.max_year,
                expression,
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
            read_passage,
        )?
        .collect()
}

struct VectorHit {
    cosine: f32,
    passage: RetrievedPassage,
}

// The worst candidate sorts last, at the root of the max-heap.
impl Ord for VectorHit {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cosine
            .total_cmp(&self.cosine)
            .then_with(|| self.passage.passage_id.cmp(&other.passage.passage_id))
    }
}
impl PartialOrd for VectorHit {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for VectorHit {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for VectorHit {}

fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| f64::from(x) * f64::from(y))
        .sum()
}

fn vector_hits(
    conn: &Connection,
    filter: &CandidateFilter,
    query: &[f32],
    limit: usize,
) -> Result<Vec<VectorHit>, StoreError> {
    let norm = dot(query, query).sqrt();
    if norm == 0.0 || limit == 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(&format!("{CANDIDATES} AND p.embedding IS NOT NULL"))?;
    let mut rows = stmt.query(params![
        filter.topic,
        filter.paper_ids,
        filter.author,
        filter.min_year,
        filter.max_year
    ])?;
    let mut heap = BinaryHeap::<VectorHit>::new();
    while let Some(row) = rows.next()? {
        let id = PassageId::new(row.get("id")?);
        let ValueRef::Blob(blob) = row.get_ref("embedding")? else {
            continue;
        };
        let Ok(v) = embedding::decode(blob) else {
            tracing::debug!(passage_id = %id, "Skipping corrupt passage embedding");
            continue;
        };
        let length = dot(&v, &v).sqrt();
        if length == 0.0 {
            continue;
        }
        let cosine = (dot(query, &v) / (norm * length)) as f32;
        if heap.len() == limit {
            if heap.peek().is_some_and(|worst| {
                cosine < worst.cosine || (cosine == worst.cosine && id > worst.passage.passage_id)
            }) {
                continue;
            }
            heap.pop();
        }
        heap.push(VectorHit {
            cosine,
            passage: read_passage(row)?,
        });
    }
    Ok(heap.into_sorted_vec())
}

fn fuse(
    keywords: Vec<RetrievedPassage>,
    vectors: Vec<VectorHit>,
    config: &RetrievalConfig,
) -> Vec<RetrievedPassage> {
    let mut hits = HashMap::new();
    for (index, mut hit) in keywords.into_iter().enumerate() {
        hit.fts_rank = Some(index + 1);
        hits.insert(hit.passage_id, hit);
    }
    for (index, VectorHit { cosine, passage }) in vectors.into_iter().enumerate() {
        let hit = hits.entry(passage.passage_id).or_insert(passage);
        hit.vector_rank = Some(index + 1);
        hit.cosine = Some(cosine);
    }
    let mut passages: Vec<_> = hits.into_values().collect();
    for hit in &mut passages {
        hit.score = [hit.fts_rank, hit.vector_rank]
            .into_iter()
            .flatten()
            .map(|rank| 1.0 / (config.rrf_k as f64 + rank as f64))
            .sum();
    }
    passages.sort_unstable_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(a.passage_id.cmp(&b.passage_id))
    });
    passages.truncate(config.top_n);
    passages
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::future::BoxFuture;
    use llm::{
        stub::HashEmbedder,
        traits::{EmbeddingResponse, ModelError},
    };
    use proptest::prelude::*;

    const TOPIC: TopicId = TopicId::new(1);
    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    #[test]
    fn quotes_only_bounded_literal_words() {
        for (input, expected) in [
            (r#""foo" NEAR(bar)"#, r#""foo" OR "NEAR" OR "bar""#),
            ("title:x", r#""title" OR "x""#),
            ("a* -b", r#""b""#),
            ("(", ""),
            ("", ""),
            (" ?!! ", ""),
            ("THE and of", ""),
            ("café 東京", r#""café" OR "東京""#),
        ] {
            assert_eq!(match_expression(input), expected);
        }
        assert_eq!(
            match_expression(&"word ".repeat(1000)),
            vec!["\"word\""; 32].join(" OR ")
        );
    }

    proptest! {
        #[test]
        fn arbitrary_text_is_valid_fts(query in any::<String>()) {
            let conn = Connection::open_in_memory()?;
            conn.execute_batch("CREATE VIRTUAL TABLE ft USING fts5(text)")?;
            let expression = match_expression(&query);
            if !expression.is_empty() {
                let _: i64 = conn.query_row("SELECT count(*) FROM ft WHERE ft MATCH ?1", [expression], |r| r.get(0))?;
            }
        }
    }

    async fn fixture() -> TestResult<Retriever> {
        let db = Db::open_in_memory()?;
        let config = RetrievalConfig::default();
        let response = HashEmbedder
            .embed(&EmbeddingRequest {
                context: CallContext {
                    topic_id: Some(TOPIC),
                    operation: UsageOperation::Embed,
                    model: config.embedding_model.clone(),
                },
                dimensions: embedding::EMBEDDING_DIMS,
                inputs: vec!["solar wind".into(), "solar flare".into()],
            })
            .await?;
        let wind = embedding::encode(response.embeddings.first().ok_or("missing wind")?)?;
        let flare = embedding::encode(response.embeddings.last().ok_or("missing flare")?)?;
        db.call(move |conn| {
            conn.execute_batch("
                INSERT INTO topic(id,name,name_key,created_at,updated_at)
                VALUES (1,'Sky','sky','',''),(2,'Space','space','','');
                INSERT INTO paper(id,title,status,metadata_source,created_at,updated_at) VALUES
                    (1,'Wind','ready','user','',''), (2,'Flare','ready','user','',''),
                    (3,'Other','ready','user','',''), (4,'Draft','processing','user','',''),
                    (5,'Metadata','metadata_only','user','','');
                UPDATE paper SET year = 2020 WHERE id = 1;
                INSERT INTO topic_paper VALUES (1,1,''),(1,2,''),(2,3,''),(1,4,''),(1,5,'');")?;
            for (id, paper, refs) in [(1,1,false),(2,2,false),(3,3,false),(4,4,false),(5,5,false),(6,1,true)] {
                let (text, blob) = if id == 2 { ("solar flare", &flare) } else { ("solar wind", &wind) };
                conn.execute("INSERT INTO passage(id,paper_id,ordinal,page_start,page_end,char_start,char_end,section,text,embedding,in_references)
                    VALUES (?1,?2,?1,2,3,0,?3,'Results',?4,?5,?6)",
                    params![id,paper,text.len() as i64,text,blob,refs])?;
            }
            Ok(())
        }).await?;
        Ok(Retriever::new(db, Arc::new(HashEmbedder), config))
    }

    #[tokio::test]
    async fn both_lists_respect_membership_status_references_and_scope() -> TestResult {
        let search = fixture().await?;
        for (scope, expected) in [
            (vec![], vec![1, 2]),
            (vec![PaperId::new(2), PaperId::new(3)], vec![2]),
        ] {
            let Retrieval::Hits { passages, degraded } =
                search.retrieve(TOPIC, &scope, "solar").await?
            else {
                return Err("missed solar passages".into());
            };
            assert!(!degraded);
            assert_eq!(
                passages
                    .iter()
                    .map(|p| p.passage_id.get())
                    .collect::<Vec<_>>(),
                expected
            );
            for (i, p) in passages.iter().enumerate() {
                assert!(p.text.contains("solar"));
                assert_eq!(p.year, (p.paper_id == PaperId::new(1)).then_some(2020));
                assert_eq!((p.fts_rank, p.vector_rank), (Some(i + 1), Some(i + 1)));
                assert_eq!(
                    (p.page_start, p.page_end, p.section.as_deref()),
                    (2, 3, Some("Results"))
                );
            }
        }
        assert_eq!(
            search.retrieve(TOPIC, &[PaperId::new(3)], "solar").await?,
            Retrieval::NotRelevant { best_cosine: None }
        );
        Ok(())
    }

    #[tokio::test]
    async fn fusion_sums_one_based_ranks_and_breaks_ties_by_id() -> TestResult {
        let search = fixture().await?;
        let Retrieval::Hits { passages, .. } = search.retrieve(TOPIC, &[], "solar").await? else {
            return Err("missing fixtures".into());
        };
        let reversed = passages
            .iter()
            .rev()
            .cloned()
            .map(|passage| VectorHit {
                cosine: 0.5,
                passage,
            })
            .collect();
        let fused = fuse(
            passages,
            reversed,
            &RetrievalConfig {
                top_n: 1,
                ..Default::default()
            },
        );
        assert_eq!(fused.len(), 1);
        let first = fused.first().ok_or("no first hit")?;
        assert_eq!(first.passage_id, PassageId::new(1));
        assert_eq!((first.fts_rank, first.vector_rank), (Some(1), Some(2)));
        assert_eq!(first.score, 1.0 / 61.0 + 1.0 / 62.0);
        Ok(())
    }

    #[tokio::test]
    async fn refuses_unrelated_questions_but_keeps_keyword_matches() -> TestResult {
        let mut search = fixture().await?;
        assert!(
            matches!(search.retrieve(TOPIC,&[],"volcanoes").await?, Retrieval::NotRelevant { best_cosine: Some(c) } if c < 0.3)
        );
        search.config.refusal_threshold = 1.0;
        search.config.vector_k = 1;
        let Retrieval::Hits { passages, .. } = search.retrieve(TOPIC, &[], "flare").await? else {
            return Err("missed flare".into());
        };
        let first = passages.first().ok_or("missing flare")?;
        assert_eq!(first.text, "solar flare");
        assert_eq!(first.vector_rank, Some(1));
        assert!(first.cosine.is_some_and(|c| c < 1.0));
        Ok(())
    }

    #[tokio::test]
    async fn semantic_hit_at_the_threshold_is_enough() -> TestResult {
        let mut search = fixture().await?;
        search.config.fts_k = 0;
        search.config.vector_k = 1;
        search.config.refusal_threshold = 1.0;
        let Retrieval::Hits {
            passages,
            degraded: false,
        } = search.retrieve(TOPIC, &[], "solar flare").await?
        else {
            return Err("declined an exact vector match".into());
        };
        assert_eq!(passages.len(), 1);
        let hit = passages.first().ok_or("missing semantic hit")?;
        assert_eq!(hit.text, "solar flare");
        assert_eq!(
            (hit.fts_rank, hit.vector_rank, hit.cosine),
            (None, Some(1), Some(1.0))
        );
        Ok(())
    }

    #[tokio::test]
    async fn missing_and_corrupt_embeddings_leave_keyword_hits() -> TestResult {
        let search = fixture().await?;
        search
            .db
            .call(|conn| {
                conn.execute("UPDATE passage SET embedding=NULL WHERE id=1", [])?;
                conn.execute(
                    "UPDATE passage SET embedding=?1 WHERE id=2",
                    [vec![255_u8; embedding::EMBEDDING_BYTES]],
                )?;
                Ok(())
            })
            .await?;
        let Retrieval::Hits {
            passages,
            degraded: false,
        } = search.retrieve(TOPIC, &[], "solar").await?
        else {
            return Err("missing keyword fallback".into());
        };
        assert_eq!(passages.len(), 2);
        assert!(
            passages
                .iter()
                .all(|p| p.vector_rank.is_none() && p.cosine.is_none())
        );
        Ok(())
    }

    struct Offline;
    impl Embedder for Offline {
        fn embed<'a>(
            &'a self,
            _: &'a EmbeddingRequest,
        ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
            Box::pin(async { Err(ModelError::MissingApiKey) })
        }
    }

    #[tokio::test]
    async fn unavailable_embedding_requires_keyword_fallback() -> TestResult {
        let mut search = fixture().await?;
        search.embedder = Arc::new(Offline);
        let Retrieval::Hits {
            passages,
            degraded: true,
        } = search.retrieve(TOPIC, &[], "wind").await?
        else {
            return Err("missing degraded flag".into());
        };
        assert_eq!(passages.len(), 1);
        assert!(
            passages
                .iter()
                .all(|p| p.text.contains("solar wind") && p.score == 1.0 / 61.0)
        );
        assert!(matches!(
            search.retrieve(TOPIC, &[], "volcanoes").await,
            Err(SearchError::EmbeddingUnavailable)
        ));
        Ok(())
    }
}
