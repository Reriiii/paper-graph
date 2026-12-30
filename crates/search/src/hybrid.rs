//! Topic-scoped keyword and semantic retrieval for grounded answers.

mod adaptive;
mod local;
pub use adaptive::{missing_part_question, question_part_count, question_parts};

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
    sync::Arc,
};

use domain::{
    enums::UsageOperation,
    ids::{PaperId, PassageId, TopicId},
    search::{SearchFilter, SearchMode},
    settings::{ChatEmbedding, ChatReranker, Settings},
};
use llm::traits::{CallContext, Embedder, EmbeddingRequest, check_embeddings};
use rusqlite::{Connection, Row, params, types::ValueRef};
use store::{
    authors::normalize_name,
    connections::graph_candidates,
    db::{Db, StoreError},
    embedding,
    papers::{ReadyBodyPaper, ready_body_papers},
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
    /// Only a configured hosted retriever may send scoped passages for ranking.
    pub rerank_model: Option<&'static str>,
    /// Search only the text index when the workspace runs without embeddings.
    pub keyword_only: bool,
    /// Allow in-memory lexical backup for a failed free NVIDIA service.
    pub local_backup: bool,
    /// Select the local vector namespace, if configured.
    pub local_vector_model: Option<String>,
}

impl From<&Settings> for RetrievalConfig {
    fn from(settings: &Settings) -> Self {
        let chat = settings.chat_retrieval();
        let index = chat
            .map(|c| c.embedding.id())
            .or_else(|| settings.models.local_vector_model());
        let depth = chat.map_or(settings.retrieval.passages_per_answer, |c| c.passages);
        Self {
            fts_k: 50,
            vector_k: 50,
            rrf_k: 60,
            rerank_model: chat.and_then(|c| c.reranker.id()),
            top_n: usize::try_from(depth).unwrap_or(10),
            refusal_threshold: settings.retrieval.refusal_threshold,
            embedding_model: index.unwrap_or(&settings.models.embedding_model).to_owned(),
            keyword_only: (settings.models.is_local() && index.is_none())
                || chat.is_some_and(|c| c.embedding == domain::settings::ChatEmbedding::Keyword),
            local_backup: settings.models.free_only && settings.models.is_nvidia(),
            local_vector_model: index.map(str::to_owned),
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
    /// Passages in final retrieval order.
    Hits {
        /// Eligible sources for the answer.
        passages: Vec<RetrievedPassage>,
        /// True when query embedding or reranking was unavailable.
        degraded: bool,
    },
    /// Decline the question without calling the answer model.
    NotRelevant {
        /// Highest semantic similarity, if any usable vectors were found.
        best_cosine: Option<f32>,
    },
}

/// Retrieval and the extra evidence checks applicable to a graph-assisted question.
#[derive(Debug)]
pub struct GraphRetrieval {
    /// Passages or refusal from the shared retrieval path.
    pub retrieval: Retrieval,
    /// Whether graph evidence changed the selected passages.
    pub assisted: bool,
    /// Identified papers in a two-paper comparison.
    pub comparison_papers: Option<[PaperId; 2]>,
    /// Whether the question asks for a detailed research comparison.
    pub detailed_comparison: bool,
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

type RankObserver = fn(&str, &'static str, &[RetrievedPassage]);
tokio::task_local! {
    static OBSERVER: RankObserver;
}

/// Observe ordered candidates only during an explicit local evaluation.
/// No implicit propagation to other tasks, including concurrent web requests.
pub async fn observe_ranks<T>(observer: RankObserver, work: impl Future<Output = T>) -> T {
    OBSERVER.scope(observer, work).await
}

impl Retriever {
    /// Read the complete ordered text of one selected, ready paper for a local
    /// operator. A partial scan cannot establish the size of a collection.
    ///
    /// # Errors
    /// Returns a storage error if the scoped read fails.
    pub async fn ordered_body(
        &self,
        topic: TopicId,
        scope: &[PaperId],
    ) -> Result<Option<Vec<RetrievedPassage>>, StoreError> {
        let [paper] = scope else { return Ok(None) };
        let paper = paper.get();
        self.db
            .call(move |conn| {
                let mut statement = conn.prepare(
                    "SELECT p.id,p.paper_id,b.title,b.year,p.page_start,p.page_end,
                        p.section,p.text,p.char_start,p.char_end
                 FROM passage p JOIN paper b ON b.id=p.paper_id
                 JOIN topic_paper t ON t.paper_id=b.id
                 WHERE t.topic_id=?1 AND b.id=?2 AND b.status='ready'
                   AND p.in_references=0 AND p.section IS NOT ?3
                 ORDER BY p.ordinal LIMIT 513",
                )?;
                let mut rows = statement.query(params![
                    topic.get(),
                    paper,
                    domain::dto::IMAGE_REGION_SECTION
                ])?;
                let mut batch = Vec::new();
                let mut remaining = 512 * 1024usize;
                while let Some(row) = rows.next()? {
                    if batch.len() >= 512 {
                        return Ok(None);
                    }
                    for column in ["title", "section", "text"] {
                        if let ValueRef::Text(value) = row.get_ref(column)? {
                            let Some(next) = remaining.checked_sub(value.len()) else {
                                return Ok(None);
                            };
                            remaining = next;
                        }
                    }
                    batch.push(read_passage(row)?);
                }
                Ok((!batch.is_empty()).then_some(batch))
            })
            .await
    }

    /// Resolve an image citation for the only ready source in the current selection.
    pub async fn image_region(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        page: u32,
    ) -> Result<Option<RetrievedPassage>, StoreError> {
        let hits = self
            .page_evidence(
                topic,
                scope,
                Some(page),
                domain::dto::IMAGE_REGION_SECTION,
                domain::dto::IMAGE_REGION_PREFIX.to_owned(),
                None,
            )
            .await?;
        Ok(if hits.len() == 1 {
            hits.into_iter().next()
        } else {
            None
        })
    }

    /// Read up to two geometrically verified URLs in the requested color on one selected PDF.
    pub async fn boxed_urls(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        page: u32,
        color: &str,
    ) -> Result<Vec<RetrievedPassage>, StoreError> {
        self.page_evidence(
            topic,
            scope,
            Some(page),
            domain::dto::BOXED_URL_SECTION,
            format!("URL in {color} box:\n"),
            None,
        )
        .await
    }

    /// True only when the sole selected ready paper has original images and
    /// no indexed body text. References alone are not usable for answers.
    ///
    /// # Errors
    /// Returns a storage error if the scoped check cannot complete.
    pub async fn image_only(&self, topic: TopicId, scope: &[PaperId]) -> Result<bool, StoreError> {
        let [paper] = scope else {
            return Ok(false);
        };
        let paper = paper.get();
        self.db
            .call(move |conn| {
                Ok(conn.query_row(
                    "SELECT EXISTS (
                    SELECT 1 FROM topic_paper t JOIN paper b ON b.id=t.paper_id
                    WHERE t.topic_id=?1 AND b.id=?2 AND b.status='ready'
                    AND EXISTS (SELECT 1 FROM passage p WHERE p.paper_id=b.id
                        AND p.in_references=0 AND p.section=?3)
                    AND NOT EXISTS (SELECT 1 FROM passage p WHERE p.paper_id=b.id
                        AND p.in_references=0 AND p.section IS NOT ?3 AND length(trim(p.text))>0)
                )",
                    params![topic.get(), paper, domain::dto::IMAGE_REGION_SECTION],
                    |row| row.get(0),
                )?)
            })
            .await
    }

    /// List printed visual labels from selected ready papers for tool discovery.
    /// These locations are navigation hints only. Re-resolve each request with page_snapshot.
    ///
    /// # Errors
    /// Propagates database failures.
    pub async fn visual_labels(
        &self,
        topic: TopicId,
        scope: &[PaperId],
    ) -> Result<Vec<(i64, i64, String)>, StoreError> {
        if scope.is_empty() {
            return Ok(Vec::new());
        }
        let filter = CandidateFilter::new(topic, scope, None, None);
        self.db.call(move |conn|{
            let mut q=conn.prepare(
                "SELECT p.paper_id,p.page_start,substr(p.text,1,512) FROM passage p
                 JOIN paper b ON b.id=p.paper_id JOIN topic_paper t ON b.id=t.paper_id
                 WHERE t.topic_id=?1 AND b.status='ready' AND p.paper_id IN (SELECT value FROM json_each(?2))
                 AND p.in_references=0 AND p.section=?3 AND p.page_start=p.page_end
                 AND substr(p.text,1,length(?4)+1)=?4||char(10) ORDER BY p.paper_id,p.ordinal LIMIT 64")?;
            let rows=q.query_map(params![filter.topic,filter.paper_ids,domain::dto::IMAGE_REGION_SECTION,domain::dto::PAGE_SNAPSHOT_LABEL],
                |row|Ok((row.get(0)?,row.get(1)?,row.get::<_,String>(2)?)))?;
            let mut labels=Vec::new();
            for item in rows {
                let (paper,page,text)=item?;
                for line in text.lines().skip(1).take(8) {
                    if let Some((kind,label))=line.split_once(' ') && let Some(key)=domain::dto::visual_caption_key(kind,label) {
                        labels.push((paper,page,key));
                    }
                }
            }
            Ok(labels)
        }).await
    }

    /// Resolve the one page snapshot at an explicit location or a unique printed caption.
    pub async fn page_snapshot(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        page: Option<u32>,
        caption: Option<String>,
    ) -> Result<Option<RetrievedPassage>, StoreError> {
        if page.is_none() && caption.is_none() {
            return Ok(None);
        }
        let hits = self
            .page_evidence(
                topic,
                scope,
                page,
                domain::dto::IMAGE_REGION_SECTION,
                domain::dto::PAGE_SNAPSHOT_LABEL.to_owned(),
                caption.clone(),
            )
            .await?;
        let [hit] = hits.as_slice() else {
            return Ok(None);
        };
        let unique = caption.is_none_or(|caption| {
            hit.text
                .lines()
                .skip(1)
                .filter(|line| *line == caption)
                .count()
                == 1
        });
        Ok(if unique {
            hits.into_iter().next()
        } else {
            None
        })
    }

    async fn page_evidence(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        page: Option<u32>,
        section: &'static str,
        prefix: String,
        caption: Option<String>,
    ) -> Result<Vec<RetrievedPassage>, StoreError> {
        let filter = CandidateFilter::new(topic, scope, None, None);
        self.db
            .call(move |conn| {
                let mut statement = conn.prepare(
                    "WITH selected AS (
                    SELECT b.id, b.title, b.year FROM topic_paper t JOIN paper b ON b.id=t.paper_id
                    WHERE t.topic_id=?1 AND b.status='ready'
                        AND (?2='[]' OR b.id IN (SELECT value FROM json_each(?2))) LIMIT 2
                 )
                 SELECT p.id, p.paper_id, b.title, b.year, p.page_start, p.page_end,
                    p.section, p.text, p.char_start, p.char_end
                 FROM passage p JOIN selected b ON b.id=p.paper_id
                 WHERE (?3 IS NULL OR p.page_start=?3) AND p.page_start=p.page_end
                    AND p.section=?4 AND p.in_references=0 AND substr(p.text,1,length(?5))=?5
                    AND (?6 IS NULL OR instr(p.text||char(10),char(10)||?6||char(10))>0)
                    AND (SELECT count(*) FROM selected)=1 ORDER BY p.id LIMIT 2",
                )?;
                let hits = statement
                    .query_map(
                        params![
                            filter.topic,
                            filter.paper_ids,
                            page,
                            section,
                            prefix,
                            caption
                        ],
                        read_passage,
                    )?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(hits)
            })
            .await
    }

    /// Read a bounded set of chart series within the selected sources.
    ///
    /// # Errors
    /// Returns a storage error if the scoped lookup fails.
    pub async fn chart_series(
        &self,
        topic: TopicId,
        scope: &[PaperId],
    ) -> Result<Vec<RetrievedPassage>, StoreError> {
        let filter = CandidateFilter::new(topic, scope, None, None);
        self.db.call(move |conn| {
            let sql = format!("SELECT c.* FROM ({CANDIDATES}) c WHERE c.page_start=c.page_end
                AND c.text LIKE 'Chart: %' AND instr(c.text, char(10) || 'Series: ') > 0 ORDER BY c.id LIMIT 11");
            let mut statement = conn.prepare(&sql)?;
            let hits = statement.query_map(params![filter.topic, filter.paper_ids, filter.author, filter.min_year, filter.max_year], read_passage)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(if hits.len() > 10 { Vec::new() } else { hits })
        }).await
    }
    /// Fetch a bounded set of labelled operand rows for deterministic comparison.
    /// An overflowing candidate set is ambiguous and is returned as empty.
    ///
    /// # Errors
    /// Returns a storage error if the scoped passage search fails.
    pub async fn count_rows(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        metric: &str,
        operands: [&str; 2],
    ) -> Result<Vec<RetrievedPassage>, StoreError> {
        let filter = CandidateFilter::new(topic, scope, None, None);
        let phrase = |value: &str| format!("\"{}\"", value.replace('"', "\"\""));
        if std::iter::once(metric)
            .chain(operands)
            .any(|part| part.len() > 100 || !part.chars().any(char::is_alphanumeric))
        {
            return Ok(Vec::new());
        }
        let expression = format!(
            "{} AND ({} OR {})",
            phrase(metric),
            phrase(operands[0]),
            phrase(operands[1])
        );
        self.db
            .call(move |conn| {
                let hits = labelled_keyword_hits(conn, &filter, &expression)?;
                Ok(if hits.len() > 10 { Vec::new() } else { hits })
            })
            .await
    }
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
        Ok(self
            .retrieve_mode(topic, scope, query, false)
            .await?
            .retrieval)
    }

    /// Search a topic and consider one hop from sources identified by the question or fixed scope.
    /// An empty scope denotes all ready sources, as in baseline retrieval.
    ///
    /// # Errors
    /// Returns an error when baseline passage search is unavailable.
    pub async fn retrieve_with_graph(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
    ) -> Result<GraphRetrieval, SearchError> {
        self.retrieve_mode(topic, scope, query, true).await
    }

    /// Retrieve evidence and report whether Chat needs to verify numerical comparisons.
    ///
    /// # Errors
    /// Returns an error if the passage search is unavailable.
    pub async fn retrieve_mode(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
        use_graph: bool,
    ) -> Result<GraphRetrieval, SearchError> {
        let started = std::time::Instant::now();
        let sparse = self.config.embedding_model == ChatEmbedding::Sparse.id();
        let vector = if self.config.keyword_only || sparse {
            None
        } else {
            embed_query(
                self.embedder.as_ref(),
                topic,
                &self.config.embedding_model,
                query,
            )
            .await
        };
        let embedded = std::time::Instant::now();
        let mut degraded = vector.is_none() && !self.config.keyword_only && !sparse;
        let mut config = self.config.clone();
        let depth = config.top_n;
        // A pinned reranker can also score keyword candidates without a vector index.
        let rerank = config.rerank_model;
        if rerank.is_some() && !use_graph {
            config.top_n = config.top_n.max(24);
        }
        let original_query = query;
        let filter = CandidateFilter::new(topic, scope, None, None);
        let expression = match_expression(query);
        let query = query.to_owned();
        let words: Vec<_> = terms(&query).take(256).map(str::to_lowercase).collect();
        let detailed_comparison = words.iter().any(|word| COMPARISON.contains(&word.as_str()))
            && words
                .iter()
                .any(|word| COMPARISON_DETAIL.contains(&word.as_str()));
        let scope = scope.to_vec();
        let (mut ranked, assisted, comparison_papers, blend, local_vectors) = self.db.call(move |conn| {
            let tx = conn.transaction()?;
            let vector = vector.as_deref();
            let limit = config.top_n;
            let adaptive = !use_graph && !detailed_comparison && vector.is_some() && scope.len() != 1;
            if adaptive {
                config.top_n = config.fts_k.saturating_add(config.vector_k);
            }
            let mut ranked = rank_in_snapshot(&tx, &filter, &expression, vector, &config)?;
            let backup = config.local_backup && config.embedding_model == domain::settings::NVIDIA_EMBED
                && ranked.best_cosine.is_none();
            if sparse || backup {
                config.top_n = depth;
                ranked = local::rank(&tx, &filter, &query, &config, ranked.passages)?;
            }
            config.top_n = if sparse || backup { depth } else { limit };
            let blend = adaptive && !backup && ranked.passages.first().is_some_and(|first|
                ranked.passages.iter().any(|p|p.paper_id != first.paper_id));
            if blend && rerank.is_some() {
                protect_papers(&mut ranked.passages, limit, config.refusal_threshold);
            } else if adaptive && !blend {
                ranked.passages.truncate(limit);
            }
            let focused = detailed_comparison && focus_comparison(&tx, topic, &scope, (&query, &words), vector, &config, &mut ranked)?;
            let mut assisted = false;
            let mut comparison_papers = if use_graph && focused {
                <[PaperId; 2]>::try_from(scope.as_slice()).ok()
            } else {
                None
            };
            if use_graph && !focused {
                // Only the first ten passages can be used in the answer prompt.
                const ANSWER_LIMIT: usize = 10;
                config.top_n = config.top_n.min(ANSWER_LIMIT);
                match expand_graph(&tx, topic, &scope, &query, vector, &config, &mut ranked) {
                    Ok((used, papers)) => {
                        assisted = used;
                        comparison_papers = papers;
                    }
                    Err(error) => tracing::debug!(%error, "Using baseline retrieval because graph evidence is unavailable"),
                }
            }
            tx.commit()?;
            Ok((ranked, assisted, comparison_papers, blend, sparse || backup))
        }).await?;
        if local_vectors {
            degraded |= !sparse;
            let _ =
                OBSERVER.try_with(|sink| sink(original_query, "local_sparse", &ranked.passages));
        }
        let relevant = assisted || ranked.relevant(self.config.refusal_threshold);
        let _ = OBSERVER.try_with(|sink| sink(original_query, "hybrid", &ranked.passages));
        let fused = std::time::Instant::now();
        let candidates = ranked.passages.len();
        if let Some(model) = rerank
            && relevant
        {
            let use_local = Some(model) == ChatReranker::Local.id()
                || (local_vectors
                    && self.config.local_backup
                    && model == domain::settings::NVIDIA_RERANK);
            let ranked_ok = !use_local
                && rerank_passages(
                    self.embedder.as_ref(),
                    model,
                    topic,
                    original_query,
                    &mut ranked.passages,
                )
                .await;
            let local_rank = use_local || (!ranked_ok && self.config.local_backup);
            if local_rank {
                local::rerank(original_query, &mut ranked.passages);
            }
            degraded |= !ranked_ok && Some(model) != ChatReranker::Local.id();
            let _ = OBSERVER.try_with(|sink| {
                sink(
                    original_query,
                    if local_rank {
                        "local_rerank"
                    } else if ranked_ok {
                        "reranked"
                    } else {
                        "rerank_failed"
                    },
                    &ranked.passages,
                )
            });
        }
        if blend && relevant && !degraded && rerank.is_some() {
            protect_missing_source(
                &mut ranked.passages,
                self.config.top_n,
                self.config.refusal_threshold,
            );
        } else if blend && relevant && !degraded {
            blend_semantic(
                &mut ranked.passages,
                self.config.top_n,
                self.config.refusal_threshold,
            );
        }
        if rerank.is_some() || blend {
            ranked.passages.truncate(self.config.top_n);
        }
        let _ = OBSERVER.try_with(|sink| {
            sink(
                original_query,
                "selected",
                if relevant { &ranked.passages } else { &[] },
            )
        });
        tracing::debug!(
            embedding_ms = embedded.duration_since(started).as_millis() as u64,
            local_rank_ms = fused.duration_since(embedded).as_millis() as u64,
            reranker_ms = fused.elapsed().as_millis() as u64,
            candidates,
            passages = ranked.passages.len(),
            relevant,
            degraded,
            assisted,
            "ranked initial chat evidence"
        );
        let retrieval = if relevant {
            Retrieval::Hits {
                passages: ranked.passages,
                degraded,
            }
        } else if degraded && self.config.local_vector_model.is_none() {
            return Err(SearchError::EmbeddingUnavailable);
        } else {
            Retrieval::NotRelevant {
                best_cosine: ranked.best_cosine,
            }
        };
        Ok(GraphRetrieval {
            retrieval,
            assisted,
            comparison_papers,
            detailed_comparison,
        })
    }
}

// Reserve the leading vector hits and each strongly matching paper's best passage
// before the remote cutoff. Keep the original fusion order for ties and failures.
fn protect_papers(passages: &mut Vec<RetrievedPassage>, limit: usize, threshold: f64) {
    if passages.len() <= limit {
        return;
    }
    let mut semantic: Vec<_> = passages
        .iter()
        .filter(|p| {
            p.vector_rank.is_some_and(|r| r <= 10)
                && p.cosine.is_some_and(|c| f64::from(c) >= threshold)
        })
        .collect();
    semantic.sort_by_key(|p| p.vector_rank);
    let mut papers = HashSet::new();
    let keep: HashSet<_> = semantic
        .into_iter()
        .filter(|p| papers.insert(p.paper_id) || p.vector_rank <= Some(5))
        .take(limit / 2)
        .map(|p| p.passage_id)
        .collect();
    let mut remaining = limit - keep.len();
    passages.retain(|p| {
        if keep.contains(&p.passage_id) {
            return true;
        }
        if remaining == 0 {
            return false;
        }
        remaining -= 1;
        true
    });
}

// Keep the reranker's order unless it drops the strongest semantic source entirely.
fn protect_missing_source(passages: &mut [RetrievedPassage], depth: usize, threshold: f64) {
    if depth > 1
        && let Some(index) = passages.iter().position(|p| {
            p.vector_rank == Some(1) && p.cosine.is_some_and(|score| f64::from(score) >= threshold)
        })
        && index >= depth
        && !passages[..depth]
            .iter()
            .any(|p| p.paper_id == passages[index].paper_id)
    {
        passages[1..=index].rotate_right(1);
    }
}

// Alternate the two orders, keeping the first occurrence of each passage.
fn blend_semantic(passages: &mut [RetrievedPassage], depth: usize, threshold: f64) {
    let order: HashMap<_, _> = passages
        .iter()
        .enumerate()
        .map(|(index, p)| {
            let primary = (index, false);
            let slot = p
                .vector_rank
                .filter(|&rank| {
                    rank <= depth && p.cosine.is_some_and(|c| f64::from(c) >= threshold)
                })
                .map_or(primary, |rank| primary.min((rank.saturating_sub(1), true)));
            (p.passage_id, slot)
        })
        .collect();
    passages.sort_by_key(|p| order.get(&p.passage_id).copied());
}

/// Reorder the already authorized candidates without changing their original
/// score metadata. Leave the fused list intact on any provider failure.
pub(crate) async fn rerank_passages(
    embedder: &dyn Embedder,
    model: &str,
    topic: TopicId,
    query: &str,
    passages: &mut Vec<RetrievedPassage>,
) -> bool {
    if Some(model) == ChatReranker::Local.id() {
        local::rerank(query, passages);
        return true;
    }
    if passages.len() < 2 {
        return true;
    }
    let ctx = CallContext {
        model: model.into(),
        operation: UsageOperation::Embed,
        topic_id: Some(topic),
    };
    let texts: Vec<_> = passages.iter().map(|p| p.text.as_str()).collect();
    // Reranking is optional. Drop slow requests while the fused candidates
    // are still untouched, leaving the turn available to the reader.
    let Ok(result) = tokio::time::timeout(
        std::time::Duration::from_secs(12),
        embedder.rerank(&ctx, query, &texts),
    )
    .await
    else {
        tracing::warn!(model, "Rerank timed out, preserving hybrid order");
        return false;
    };
    match result {
        Ok(result)
            if result.scores.len() == passages.len()
                && result.scores.iter().all(|v| v.is_finite()) =>
        {
            let mut pairs: Vec<_> = result
                .scores
                .into_iter()
                .zip(std::mem::take(passages))
                .collect();
            pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
            *passages = pairs.into_iter().map(|(_, p)| p).collect();
            true
        }
        _ => {
            tracing::warn!(model, "Reranking unavailable, preserving hybrid order");
            false
        }
    }
}

pub(crate) async fn embed_query(
    embedder: &dyn Embedder,
    topic: TopicId,
    model: &str,
    query: &str,
) -> Option<Vec<f32>> {
    if model == ChatEmbedding::Sparse.id() {
        return None;
    }
    let request = EmbeddingRequest {
        context: CallContext {
            topic_id: Some(topic),
            operation: UsageOperation::Embed,
            model: model.to_owned(),
        },
        dimensions: embedding::dimensions(model),
        inputs: vec![query.to_owned()],
    };
    let work = embedder.embed_query(&request);
    let mut response = if matches!(
        model,
        domain::settings::NVIDIA_EMBED
            | domain::settings::BGE_M3
            | domain::settings::BGE_LARGE
            | domain::settings::KAGGLE_EMBED
    ) {
        tokio::time::timeout(std::time::Duration::from_secs(8), work)
            .await
            .ok()?
            .ok()?
    } else {
        work.await.ok()?
    };
    check_embeddings(&request, &response).ok()?;
    response
        .embeddings
        .pop()
        .filter(|v| v.iter().all(|x| x.is_finite()))
}

pub(crate) struct CandidateFilter {
    early_keyword: bool,
    topic: i64,
    paper_ids: String,
    author: Option<String>,
    min_year: Option<i32>,
    max_year: Option<i32>,
}

impl CandidateFilter {
    pub(crate) fn search(topic: TopicId, filter: &SearchFilter, mode: SearchMode) -> Self {
        let mut result = Self::new(
            topic,
            filter.paper_ids.as_deref().unwrap_or_default(),
            filter.author.as_deref(),
            filter.year_range,
        );
        result.early_keyword = mode == SearchMode::Keyword;
        result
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
            early_keyword: false,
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
    let ranked = rank_in_snapshot(&tx, filter, expression, vector, config)?;
    tx.commit()?;
    Ok(ranked)
}

fn rank_in_snapshot(
    db: &Connection,
    filter: &CandidateFilter,
    expression: &str,
    vector: Option<&[f32]>,
    config: &RetrievalConfig,
) -> Result<RankedPassages, StoreError> {
    let keywords = keyword_hits(db, filter, expression, config.fts_k)?;
    let vectors = vector
        .map(|vector| {
            vector_hits(
                db,
                filter,
                vector,
                config.vector_k,
                config.local_vector_model.as_deref(),
            )
        })
        .transpose()?
        .unwrap_or_default();
    Ok(RankedPassages {
        best_cosine: vectors.first().map(|hit| hit.cosine),
        has_keywords: !keywords.is_empty(),
        passages: fuse(keywords, vectors, config),
    })
}

const COMPARISON: &[&str] = &[
    "compare",
    "comparison",
    "contrast",
    "differ",
    "difference",
    "differences",
    "versus",
    "vs",
];
const COMPARISON_DETAIL: &[&str] = &[
    "benchmark",
    "dataset",
    "datasets",
    "errors",
    "evidence",
    "findings",
    "metric",
    "metrics",
    "results",
    "table",
    "tables",
];
const RELATIONSHIP: &[&str] = &[
    "cite",
    "cites",
    "cited",
    "citation",
    "references",
    "reference",
    "related",
    "relationship",
    "connect",
    "connected",
    "connection",
    "builds",
    "extends",
    "extension",
];
const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "how", "in", "is", "it", "of",
    "on", "or", "the", "to", "was", "what", "which", "who", "with",
];

fn terms(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn contiguous(haystack: &[String], needle: &[String]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|words| words == needle)
}

fn has_identifier(query: &str, identifier: &str) -> bool {
    let identifier = identifier.to_ascii_lowercase();
    let inside_id = |ch: char| ch.is_alphanumeric() || matches!(ch, '/' | '_' | '-');
    query.match_indices(&identifier).any(|(index, id)| {
        let before = &query[..index];
        let after = &query[index + id.len()..];
        let known_host = [
            "//doi.org/",
            "//dx.doi.org/",
            "//arxiv.org/abs/",
            "//openalex.org/",
        ]
        .iter()
        .any(|host| before.ends_with(host));
        let next_is_id = after.chars().next().is_some_and(inside_id)
            || after
                .strip_prefix('.')
                .and_then(|suffix| suffix.chars().next())
                .is_some_and(char::is_alphanumeric);
        (known_host || !before.chars().next_back().is_some_and(inside_id)) && !next_is_id
    })
}

fn named_anchor<'a>(
    query: &str,
    query_words: &[String],
    papers: &'a [ReadyBodyPaper],
) -> Vec<&'a ReadyBodyPaper> {
    let mut matches: Vec<_> = papers
        .iter()
        .filter_map(|paper| {
            let words: Vec<_> = terms(&paper.title).map(str::to_lowercase).collect();
            let has_title = contiguous(query_words, &words);
            let has_id = [&paper.doi, &paper.arxiv_id, &paper.openalex_id]
                .into_iter()
                .flatten()
                .any(|id| has_identifier(query, id));
            (has_title || has_id).then_some((paper, has_id, words))
        })
        .collect();
    matches.sort_by_key(|(paper, id, words)| {
        (
            std::cmp::Reverse(*id),
            std::cmp::Reverse(words.len()),
            paper.id,
        )
    });
    matches
        .iter()
        .filter(|(paper, has_id, words)| {
            *has_id
                || !matches.iter().any(|(other, _, more)| {
                    other.id != paper.id && more.len() >= words.len() && contiguous(more, words)
                })
        })
        .take(3)
        .map(|(paper, _, _)| *paper)
        .collect()
}

// Use one shared embedding and diversify only detailed comparisons. Ordinary factual
// questions and the relationship pilot keep their original ranking signals.
fn focus_comparison(
    db: &Connection,
    topic: TopicId,
    scope: &[PaperId],
    (query, words): (&str, &[String]),
    vector: Option<&[f32]>,
    config: &RetrievalConfig,
    ranked: &mut RankedPassages,
) -> Result<bool, StoreError> {
    let papers = ready_body_papers(db, topic, (!scope.is_empty()).then_some(scope))?;
    let query = query.to_lowercase();
    let named = comparison_targets(&query, words, &papers);
    let targets: Vec<_> = if (2..=4).contains(&scope.len()) && papers.len() == scope.len() {
        papers.iter().collect()
    } else {
        named
    };
    let limit = config.top_n.min(10);
    if !(2..=4).contains(&targets.len()) || targets.len() > limit {
        return Ok(false);
    }
    let title_terms: HashSet<_> = targets
        .iter()
        .flat_map(|p| terms(&p.title).map(str::to_lowercase))
        .collect();
    let mut content: Vec<_> = words
        .iter()
        .map(String::as_str)
        .filter(|term| {
            term.len() > 2
                && !STOP.contains(term)
                && !COMPARISON.contains(term)
                && !COMPARISON_DETAIL.contains(term)
                && !title_terms.contains(*term)
                && ![
                    "across",
                    "each",
                    "flag",
                    "look",
                    "name",
                    "paper",
                    "papers",
                    "report",
                    "reported",
                    "separately",
                    "shows",
                    "start",
                    "studies",
                    "study",
                    "then",
                    "these",
                ]
                .contains(term)
        })
        .collect();
    content.sort_unstable();
    content.dedup();
    if content.is_empty() {
        return Ok(false);
    }
    let nesting = words
        .iter()
        .any(|word| matches!(word.as_str(), "nested" | "nesting"));
    if nesting {
        content.extend([
            "nesting",
            "nested",
            "structure",
            "structural",
            "complex",
            "complexity",
        ]);
    }
    let expression = match_expression(&content.join(" "));
    let results_expression =
        match_expression("table figure accuracy performance benchmark metric test results");
    let mut per_paper = Vec::new();
    let mut search = config.clone();
    search.top_n = 20;
    for target in targets {
        let filter = CandidateFilter::new(topic, &[target.id], None, None);
        let mut evidence = rank_in_snapshot(db, &filter, &expression, vector, &search)?.passages;
        evidence.retain(|hit| {
            hit.fts_rank.is_some()
                || hit
                    .cosine
                    .is_some_and(|score| f64::from(score) >= config.refusal_threshold)
        });
        let mut known: HashSet<_> = evidence.iter().map(|hit| hit.passage_id).collect();
        evidence.extend(
            rank_in_snapshot(db, &filter, &results_expression, None, &search)?
                .passages
                .into_iter()
                .filter(|hit| {
                    result_signals(hit) >= 2
                        && overlaps_question(hit, &content)
                        && known.insert(hit.passage_id)
                }),
        );
        evidence.sort_by_cached_key(|hit| {
            std::cmp::Reverse((result_signals(hit), question_overlap(hit, &content)))
        });
        if nesting {
            let depth = nesting_evidence(db, &filter, &search)?;
            evidence.retain(|hit| !depth.iter().any(|item| item.passage_id == hit.passage_id));
            evidence.splice(..0, depth);
        }
        per_paper.push(evidence.into_iter());
    }
    if per_paper
        .iter()
        .filter(|papers| !papers.as_slice().is_empty())
        .count()
        < 2
    {
        return Ok(false);
    }
    let mut passages = Vec::with_capacity(limit);
    while passages.len() < limit {
        let previous = passages.len();
        let remaining = limit - previous;
        passages.extend(
            per_paper
                .iter_mut()
                .filter_map(Iterator::next)
                .take(remaining),
        );
        if passages.len() == previous {
            break;
        }
    }
    ranked.has_keywords = passages.iter().any(|hit| hit.fts_rank.is_some());
    ranked.best_cosine = passages
        .iter()
        .filter_map(|hit| hit.cosine)
        .max_by(f32::total_cmp);
    ranked.passages = passages;
    Ok(true)
}

// Search the requested failure slice separately. The nearby result passage can contain
// a caption and values without repeating the prose term used to define the test slice.
fn nesting_evidence(
    db: &Connection,
    filter: &CandidateFilter,
    config: &RetrievalConfig,
) -> Result<Vec<RetrievedPassage>, StoreError> {
    const EXPRESSION: &str = "\"nesting depth\" OR \"nested level\" OR \"nested levels\" OR \"nesting level\" OR \"nesting levels\" OR \"nested expression\" OR \"nested expressions\"";
    let ranked = rank_in_snapshot(db, filter, EXPRESSION, None, config)?;
    let anchor = ranked.passages.into_iter().max_by_key(|hit| {
        let text = hit.text.to_ascii_lowercase();
        (
            u8::from(text.contains("subsets") && text.contains("level")),
            u8::from(text.contains("complexity") && text.contains("dataset")),
            u8::from(text.contains("depth") || text.contains("levels")),
            u8::from(
                text.contains("test") || text.contains("dataset") || text.contains("benchmark"),
            ),
            u8::from(text.contains("table")),
            std::cmp::Reverse(hit.fts_rank.unwrap_or(usize::MAX)),
        )
    });
    let Some(anchor) = anchor else {
        return Ok(Vec::new());
    };
    let sql = format!(
        "SELECT c.* FROM ({CANDIDATES}) c WHERE c.page_start BETWEEN ?6 AND ?7 ORDER BY c.char_start LIMIT 20"
    );
    let mut statement = db.prepare(&sql)?;
    let same_or_next_page = statement.query_map(
        params![
            filter.topic,
            filter.paper_ids,
            filter.author,
            filter.min_year,
            filter.max_year,
            anchor.page_start,
            anchor.page_end.saturating_add(1)
        ],
        read_passage,
    )?;
    let mut nearby: Vec<_> = same_or_next_page
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|hit| hit.passage_id != anchor.passage_id && result_signals(hit) >= 2)
        .collect();
    nearby.sort_by_cached_key(|hit| {
        std::cmp::Reverse((
            result_signals(hit),
            std::cmp::Reverse(hit.char_start.abs_diff(anchor.char_end)),
        ))
    });
    if let [first, second, ..] = nearby.as_slice()
        && first.page_start <= second.page_end
        && second.page_start <= first.page_end
        && first.char_start.abs_diff(second.char_start) <= 1600
    {
        nearby.truncate(2);
        nearby.sort_by_key(|hit| hit.char_start);
        return Ok(nearby);
    }
    nearby.truncate(1);
    Ok(std::iter::once(anchor).chain(nearby).collect())
}

fn overlaps_question(hit: &RetrievedPassage, query_terms: &[&str]) -> bool {
    question_overlap(hit, query_terms) > 0
}

fn question_overlap(hit: &RetrievedPassage, query_terms: &[&str]) -> usize {
    terms(&hit.text)
        .map(str::to_lowercase)
        .filter(|word| query_terms.contains(&word.as_str()))
        .collect::<HashSet<_>>()
        .len()
}

fn comparison_targets<'a>(
    query: &str,
    words: &[String],
    papers: &'a [ReadyBodyPaper],
) -> Vec<&'a ReadyBodyPaper> {
    papers
        .iter()
        .filter(|paper| {
            let title: Vec<_> = terms(&paper.title).map(str::to_lowercase).collect();
            let has_id = [&paper.doi, &paper.arxiv_id, &paper.openalex_id]
                .into_iter()
                .flatten()
                .any(|id| has_identifier(query, id));
            let prefix = paper.title.split_once(':').map(|(prefix, _)| prefix);
            has_id
                || contiguous(words, &title)
                || prefix.is_some_and(|prefix| {
                    let alias: Vec<_> = terms(prefix).map(str::to_lowercase).collect();
                    let distinctive = alias.len() >= 2
                        || (prefix.len() >= 4
                            && prefix.bytes().any(|letter| letter.is_ascii_uppercase()));
                    distinctive
                        && contiguous(words, &alias)
                        && !papers.iter().any(|other| {
                            other.id != paper.id
                                && other
                                    .title
                                    .split_once(':')
                                    .is_some_and(|(other, _)| other.eq_ignore_ascii_case(prefix))
                        })
                })
        })
        .collect()
}

fn result_signals(hit: &RetrievedPassage) -> u8 {
    let section = hit
        .section
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let result_section = [
        "result",
        "evaluation",
        "benchmark",
        "appendix",
        "experiment",
        "ablation",
        "comparison",
    ]
    .iter()
    .any(|name| section.contains(name));
    let text = hit.text.to_ascii_lowercase();
    let measurements = text
        .split_whitespace()
        .filter(|word| {
            let word = word
                .trim_matches(|ch: char| !ch.is_ascii_digit() && ch != '.')
                .trim_end_matches('.');
            word.split_once('.').is_some_and(|(a, b)| {
                !a.is_empty()
                    && a.bytes().all(|byte| byte.is_ascii_digit())
                    && b.len() >= 2
                    && b.bytes().all(|byte| byte.is_ascii_digit())
            })
        })
        .take(8)
        .count();
    let table_or_figure = text.contains("table ") || text.contains("figure ");
    u8::from(result_section)
        + u8::from(measurements >= 3)
        + u8::from(table_or_figure)
        + u8::from(table_or_figure && measurements >= 8)
}

fn expand_graph(
    db: &Connection,
    topic: TopicId,
    scope: &[PaperId],
    query: &str,
    vector: Option<&[f32]>,
    config: &RetrievalConfig,
    ranked: &mut RankedPassages,
) -> Result<(bool, Option<[PaperId; 2]>), StoreError> {
    const MAX_ADDITIONS: usize = 2;
    let query_words: Vec<_> = terms(query).map(str::to_lowercase).take(256).collect();
    let is_comparison = query_words
        .iter()
        .any(|word| COMPARISON.contains(&word.as_str()));
    let query_lower = query.to_lowercase();
    let is_relationship = query_words
        .iter()
        .any(|word| RELATIONSHIP.contains(&word.as_str()))
        || query_lower.contains("build on");
    if !(is_comparison || is_relationship) {
        return Ok((false, None));
    }
    let papers = ready_body_papers(db, topic, (!scope.is_empty()).then_some(scope))?;
    let mut anchors = named_anchor(&query_lower, &query_words, &papers);
    if (1..=2).contains(&scope.len()) && anchors.len() < scope.len() {
        anchors = scope
            .iter()
            .filter_map(|id| papers.iter().find(|paper| paper.id == *id))
            .collect();
    }
    if !(1..=2).contains(&anchors.len()) {
        return Ok((false, None));
    }
    let seeds: Vec<_> = anchors.iter().map(|paper| paper.id).collect();
    let comparison = if is_comparison {
        <[PaperId; 2]>::try_from(seeds.as_slice()).ok()
    } else {
        None
    };
    let title_words: HashSet<_> = anchors
        .iter()
        .flat_map(|paper| terms(&paper.title).map(str::to_lowercase))
        .collect();
    let relevant_terms: HashSet<_> = query_words
        .iter()
        .map(String::as_str)
        .filter(|word| {
            word.len() > 2
                && !title_words.contains(*word)
                && !COMPARISON.contains(word)
                && !RELATIONSHIP.contains(word)
                && !STOP.contains(word)
                && ![
                    "could", "did", "does", "each", "later", "other", "original", "paper",
                    "papers", "studies", "study", "these", "this", "two", "used",
                ]
                .contains(word)
        })
        .collect();
    // A verified body passage is direct evidence for a question about the citation itself.
    let asks_for_citation_only =
        is_relationship && !is_comparison && anchors.len() == 2 && relevant_terms.is_empty();
    if relevant_terms.is_empty() && !asks_for_citation_only {
        return Ok((false, comparison));
    }
    let candidates = graph_candidates(
        db,
        topic,
        if asks_for_citation_only {
            &seeds
        } else {
            scope
        },
        &seeds,
    )?;
    if candidates.paper_ids.is_empty() && candidates.citing_passage_ids.is_empty() {
        return Ok((false, comparison));
    }
    let mut eligible = candidates.paper_ids;
    if let Some(pair) = comparison {
        eligible.extend(pair);
    }
    let relevant_expression = match_expression(
        &query_words
            .iter()
            .filter(|word| relevant_terms.contains(word.as_str()))
            .cloned()
            .collect::<Vec<_>>()
            .join(" "),
    );
    let mut extras = if eligible.is_empty() || asks_for_citation_only {
        Vec::new()
    } else {
        let filter = CandidateFilter::new(topic, &eligible, None, None);
        let mut overfetch = config.clone();
        overfetch.top_n = config.fts_k.saturating_add(config.vector_k);
        rank_in_snapshot(db, &filter, &relevant_expression, vector, &overfetch)?.passages
    };
    let citing = &candidates.citing_passage_ids;
    if !citing.is_empty() {
        // Resolve selected citation contexts in the same topic and ready scope as the ranker.
        let filter = CandidateFilter::new(topic, scope, None, None);
        let ids = citing
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT c.* FROM ({CANDIDATES}) c WHERE c.id IN (SELECT value FROM json_each(?6)) ORDER BY c.id"
        );
        let mut statement = db.prepare(&sql)?;
        let rows = statement.query_map(
            params![
                filter.topic,
                filter.paper_ids,
                filter.author,
                filter.min_year,
                filter.max_year,
                format!("[{ids}]")
            ],
            read_passage,
        )?;
        extras.extend(rows.collect::<Result<Vec<_>, _>>()?);
    }
    extras.retain(|hit| {
        asks_for_citation_only
            || passage_relevant(hit, &relevant_terms, &title_words, config.refusal_threshold)
    });
    let keep_baseline = ranked.relevant(config.refusal_threshold);
    let mut selected = if keep_baseline {
        ranked
            .passages
            .first()
            .cloned()
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let baseline_ids: HashSet<_> = ranked
        .passages
        .iter()
        .take(config.top_n)
        .map(|hit| hit.passage_id)
        .collect();
    extras.retain(|hit| !keep_baseline || !baseline_ids.contains(&hit.passage_id));
    extras.sort_by_key(|hit| !citing.contains(&hit.passage_id));
    let mut seen: HashSet<_> = selected.iter().map(|hit| hit.passage_id).collect();
    let preserved = selected.len();
    let max_additions = MAX_ADDITIONS.min(config.top_n.saturating_sub(preserved));
    for _ in 0..max_additions {
        let next = extras
            .iter()
            .enumerate()
            .filter(|(_, hit)| !seen.contains(&hit.passage_id))
            .min_by_key(|(_, hit)| {
                !comparison.is_some_and(|pair| {
                    pair.contains(&hit.paper_id)
                        && !selected
                            .iter()
                            .any(|existing| existing.paper_id == hit.paper_id)
                })
            });
        let Some((index, _)) = next else {
            break;
        };
        let next = extras.remove(index);
        seen.insert(next.passage_id);
        selected.push(next);
    }
    if selected.len() == preserved {
        return Ok((false, comparison));
    }
    if keep_baseline {
        let remaining = config.top_n.saturating_sub(selected.len());
        selected.extend(
            ranked
                .passages
                .drain(..)
                .filter(|hit| seen.insert(hit.passage_id))
                .take(remaining),
        );
    }
    ranked.passages = selected;
    Ok((true, comparison))
}

fn passage_relevant(
    hit: &RetrievedPassage,
    query_terms: &HashSet<&str>,
    title_words: &HashSet<String>,
    threshold: f64,
) -> bool {
    let mut title_match = false;
    for word in terms(&hit.text).map(str::to_lowercase) {
        if query_terms.contains(word.as_str()) {
            return true;
        }
        title_match |= title_words.contains(&word);
    }
    !title_match
        && hit
            .cosine
            .is_some_and(|cosine| f64::from(cosine) >= threshold.max(0.36))
}

pub(crate) fn match_expression(query: &str) -> String {
    query_terms(query)
        // Alphanumeric words cannot contain a quote or escape the literal.
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// Bounded query words shared by keyword retrieval and the initial evidence window.
pub fn query_terms(query: &str) -> impl Iterator<Item = &str> {
    terms(query)
        .filter(|s| !STOP.iter().any(|w| s.eq_ignore_ascii_case(w)))
        .take(32)
}

// Keep scope, body and metadata constraints identical for both eligibility rules.
macro_rules! scoped_passages {
    () => {
        "SELECT p.id, p.paper_id, b.title, b.year, p.page_start, p.page_end,
    p.section, p.text, p.char_start, p.char_end, p.embedding
    FROM passage p JOIN paper b ON b.id=p.paper_id
    JOIN topic_paper t ON t.paper_id=b.id
    WHERE t.topic_id=?1 AND p.in_references=0
    AND p.section IS NOT '[paper-graph original image]'
    AND (?2='[]' OR b.id IN (SELECT value FROM json_each(?2)))
    AND (?3 IS NULL OR EXISTS (
        SELECT 1 FROM paper_author pa JOIN author a ON a.id=pa.author_id
        WHERE pa.paper_id=b.id AND instr(a.normalized_name, ?3)=1
    ))
    AND (?4 IS NULL OR b.year >= ?4)
    AND (?5 IS NULL OR b.year <= ?5)"
    };
}

const CANDIDATES: &str = concat!(scoped_passages!(), " AND b.status='ready'");
const EARLY_KEYWORD: &str = concat!(
    scoped_passages!(),
    " AND (b.status='ready' OR (b.status='processing' AND EXISTS (
        SELECT 1 FROM job j WHERE j.paper_id=b.id AND j.status IN ('queued','running')
          AND j.stage IN ('metadata','embed','references','connect'))))"
);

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
    let candidates = if filter.early_keyword {
        EARLY_KEYWORD
    } else {
        CANDIDATES
    };
    let sql = format!(
        "SELECT c.* FROM ({candidates}) c JOIN passage_fts ON passage_fts.rowid=c.id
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

fn labelled_keyword_hits(
    conn: &Connection,
    filter: &CandidateFilter,
    expression: &str,
) -> rusqlite::Result<Vec<RetrievedPassage>> {
    let sql = format!(
        "SELECT c.* FROM ({CANDIDATES}) c JOIN passage_fts ON passage_fts.rowid=c.id
         WHERE passage_fts MATCH ?6 AND c.page_start=c.page_end
         AND c.text LIKE 'Table %' AND instr(c.text, char(10) || 'Dataset: ') > 0
         ORDER BY bm25(passage_fts), c.id LIMIT 11"
    );
    conn.prepare(&sql)?
        .query_map(
            params![
                filter.topic,
                filter.paper_ids,
                filter.author,
                filter.min_year,
                filter.max_year,
                expression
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
    local_model: Option<&str>,
) -> Result<Vec<VectorHit>, StoreError> {
    let norm = dot(query, query).sqrt();
    if norm == 0.0 || limit == 0 {
        return Ok(Vec::new());
    }
    let sql = if local_model.is_some() {
        format!(
            "SELECT c.*, v.vector AS selected_vector FROM ({CANDIDATES}) c
            JOIN passage_local_vector v ON v.passage_id = c.id WHERE v.model = ?6"
        )
    } else {
        format!(
            "SELECT c.*, c.embedding AS selected_vector FROM ({CANDIDATES}) c
            WHERE c.embedding IS NOT NULL AND ?6 IS NULL"
        )
    };
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(params![
        filter.topic,
        filter.paper_ids,
        filter.author,
        filter.min_year,
        filter.max_year,
        local_model
    ])?;
    let mut heap = BinaryHeap::<VectorHit>::new();
    while let Some(row) = rows.next()? {
        let id = PassageId::new(row.get("id")?);
        let ValueRef::Blob(blob) = row.get_ref("selected_vector")? else {
            continue;
        };
        let Ok(v) = embedding::decode_named(local_model.unwrap_or_default(), blob) else {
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

    #[tokio::test(start_paused = true)]
    async fn grounded_retrieval_local_rank_prefers_coverage_then_adjacency_and_preserves_ties()
    -> TestResult {
        let search = fixture().await?;
        let Retrieval::Hits { mut passages, .. } = search.retrieve(TOPIC, &[], "solar").await?
        else {
            return Err("missing fixture".into());
        };
        let mut separate = passages[1].clone();
        separate.text = "solar activity and flare".into();
        passages.insert(0, separate);
        local::rerank("solar flares", &mut passages);
        assert_eq!(passages[0].text, "solar flare");
        assert_eq!(passages[1].text, "solar activity and flare");
        let order = passages.clone();
        local::rerank("unrelated question", &mut passages);
        assert_eq!(passages, order);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn grounded_retrieval_free_outage_finds_word_forms_without_crossing_scope() -> TestResult
    {
        let mut search = fixture().await?;
        let mut settings = Settings::default();
        settings.models.provider = domain::settings::ModelProvider::Nvidia;
        settings.models.free_only = true;
        search.config = RetrievalConfig::from(&settings);
        search.embedder = Arc::new(llm::nvidia::Nvidia::new(None)?);
        let Retrieval::Hits {
            passages,
            degraded: true,
        } = search.retrieve(TOPIC, &[PaperId::new(2)], "flares").await?
        else {
            return Err("missing local fallback".into());
        };
        assert_eq!(passages.len(), 1);
        assert_eq!(passages[0].paper_id, PaperId::new(2));
        assert_eq!(passages[0].text, "solar flare");
        assert!(matches!(
            search.retrieve(TOPIC, &[PaperId::new(1)], "flares").await?,
            Retrieval::NotRelevant { .. }
        ));
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn grounding_stalled_nvidia_preserves_keyword_hits_and_scope() -> TestResult {
        struct Stalled;
        impl Embedder for Stalled {
            fn embed<'a>(
                &'a self,
                _: &'a EmbeddingRequest,
            ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                Box::pin(async {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    Err(ModelError::Timeout)
                })
            }
            fn rerank<'a>(
                &'a self,
                _: &'a CallContext,
                _: &'a str,
                _: &'a [&'a str],
            ) -> BoxFuture<'a, Result<llm::traits::Rankings, ModelError>> {
                Box::pin(async {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    Err(ModelError::Timeout)
                })
            }
        }
        let mut search = fixture().await?;
        let mut settings = Settings::default();
        settings.models.provider = domain::settings::ModelProvider::Nvidia;
        search.config = RetrievalConfig::from(&settings);
        search.embedder = Arc::new(Stalled);
        let started = tokio::time::Instant::now();
        let Retrieval::Hits {
            mut passages,
            degraded: true,
        } = search.retrieve(TOPIC, &[PaperId::new(1)], "solar").await?
        else {
            return Err("missing scoped fallback".into());
        };
        assert!(!passages.is_empty());
        assert!(passages.iter().all(|p| p.paper_id == PaperId::new(1)));
        let mut extra = passages.first().ok_or("missing hit")?.clone();
        extra.text = "additional candidate".into();
        passages.push(extra);
        let fused = passages.clone();
        assert!(started.elapsed() <= std::time::Duration::from_secs(20));
        let started = tokio::time::Instant::now();
        assert!(
            !rerank_passages(
                &Stalled,
                domain::settings::NVIDIA_RERANK,
                TOPIC,
                "solar",
                &mut passages
            )
            .await
        );
        assert_eq!(started.elapsed(), std::time::Duration::from_secs(12));
        assert_eq!(passages, fused);
        Ok(())
    }

    #[test]
    fn chat_selects_matching_index_and_independent_ranker() {
        use domain::settings::{
            BGE_M3, ChatEmbedding, ChatReranker, ChatRetrieval, ModelProvider, NVIDIA_RERANK,
        };
        let mut settings = Settings::default();
        settings.models.provider = ModelProvider::Nvidia;
        for (reranker, expected) in [
            (ChatReranker::Nvidia, Some(NVIDIA_RERANK)),
            (ChatReranker::Off, None),
        ] {
            settings.retrieval.chat = Some(ChatRetrieval {
                reviewer: None,
                synthesis: None,
                embedding: ChatEmbedding::Bge,
                reranker,
                passages: 5,
            });
            let config = RetrievalConfig::from(&settings);
            assert_eq!(config.embedding_model, BGE_M3);
            assert_eq!(config.local_vector_model.as_deref(), Some(BGE_M3));
            assert_eq!(config.rerank_model, expected);
            assert_eq!(config.top_n, 5);
        }
    }

    #[tokio::test]
    async fn grounding_hosted_reranks_before_truncation_in_scope() -> TestResult {
        for bge in [false, true] {
            check_ranking(bge).await?;
        }
        Ok(())
    }

    async fn check_ranking(bge: bool) -> TestResult {
        struct Flare(bool);
        impl Embedder for Flare {
            fn embed<'a>(
                &'a self,
                _: &'a EmbeddingRequest,
            ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                Box::pin(async { Err(ModelError::MissingApiKey) })
            }
            fn embed_query<'a>(
                &'a self,
                r: &'a EmbeddingRequest,
            ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                assert_eq!(
                    r.context.model,
                    if self.0 {
                        domain::settings::BGE_M3
                    } else {
                        domain::settings::NVIDIA_EMBED
                    }
                );
                assert_eq!(r.dimensions, if self.0 { 1024 } else { 512 });
                HashEmbedder.embed(r)
            }
            fn rerank<'a>(
                &'a self,
                ctx: &'a CallContext,
                q: &'a str,
                text: &'a [&'a str],
            ) -> BoxFuture<'a, Result<llm::traits::Rankings, ModelError>> {
                assert_eq!(
                    ctx.model,
                    if self.0 {
                        domain::settings::COHERE_RERANK
                    } else {
                        domain::settings::NVIDIA_RERANK
                    }
                );
                assert_eq!(q, "solar");
                assert_eq!(text.len(), 2);
                Box::pin(async move {
                    Ok(llm::traits::Rankings {
                        scores: text
                            .iter()
                            .map(|t| if t.contains("flare") { 1.0 } else { 0.0 })
                            .collect(),
                        usage: llm::traits::Usage {
                            model: ctx.model.clone(),
                            input_tokens: 10,
                            output_tokens: 0,
                        },
                    })
                })
            }
        }
        let mut search = fixture().await?;
        let mut s = Settings::default();
        s.models.provider = domain::settings::ModelProvider::Nvidia;
        s.models.bge_cohere = bge;
        s.retrieval.passages_per_answer = 1;
        search.config = RetrievalConfig::from(&s);
        search.embedder = Arc::new(Flare(bge));
        if bge {
            let model = domain::settings::BGE_M3;
            let vector = embed_query(&HashEmbedder, TOPIC, model, "heliospheric plasma")
                .await
                .ok_or("no vector")?;
            store::passages::PassageRepo::new(search.db.clone())
                .set_local_embeddings(
                    model,
                    &[(PassageId::new(1), "solar wind".into())],
                    vec![vector],
                )
                .await?;
            let Retrieval::Hits { passages, .. } = search
                .retrieve(TOPIC, &[PaperId::new(1)], "heliospheric plasma")
                .await?
            else {
                return Err("missing BGE-only match".into());
            };
            assert_eq!(passages.first().and_then(|p| p.vector_rank), Some(1));
        }
        let Retrieval::Hits { passages, degraded } = search.retrieve(TOPIC, &[], "solar").await?
        else {
            return Err("missing matches".into());
        };
        assert!(!degraded);
        assert_eq!(passages.len(), 1);
        assert_eq!(passages.first().map(|p| p.paper_id), Some(PaperId::new(2)));
        let mut fallback = passages.clone();
        let mut second = passages.first().ok_or("missing first passage")?.clone();
        second.text = "another result".into();
        fallback.push(second);
        let expected = fallback.clone();
        assert!(
            !rerank_passages(
                &HashEmbedder,
                search.config.rerank_model.ok_or("missing ranker")?,
                TOPIC,
                "solar",
                &mut fallback
            )
            .await
        );
        assert_eq!(fallback, expected);
        let Retrieval::Hits { passages, .. } =
            search.retrieve(TOPIC, &[PaperId::new(1)], "solar").await?
        else {
            return Err("missing scoped result".into());
        };
        assert_eq!(passages.first().map(|p| p.paper_id), Some(PaperId::new(1)));
        search.config.keyword_only = true;
        let Retrieval::Hits { passages, degraded } = search.retrieve(TOPIC, &[], "solar").await?
        else {
            return Err("missing keyword candidates".into());
        };
        assert!(!degraded);
        assert_eq!(passages.first().map(|p| p.paper_id), Some(PaperId::new(2)));
        Ok(())
    }

    #[tokio::test]
    async fn count_rows_require_labelled_evidence_in_ready_scoped_sources() -> TestResult {
        let search = fixture().await?;
        search.db.call(|conn| {
            for (id, paper, dataset) in [(7, 1, "Alpha"), (8, 2, "Beta"), (9, 3, "Beta"), (10, 4, "Beta")] {
                let text = format!("Table 1: Comparison\nDataset: {dataset} | QA Pairs: 200");
                conn.execute("INSERT INTO passage(id,paper_id,ordinal,page_start,page_end,char_start,char_end,section,text,in_references)
                    VALUES (?1,?2,?1,5,5,0,?3,'Results',?4,0)", params![id,paper,text.len() as i64,text])?;
            }
            Ok(())
        }).await?;
        let hits = search
            .count_rows(TOPIC, &[], "QA pairs", ["Alpha", "Beta"])
            .await?;
        assert_eq!(hits.len(), 2);
        let hits = search
            .count_rows(TOPIC, &[PaperId::new(1)], "QA pairs", ["Alpha", "Beta"])
            .await?;
        assert_eq!(hits.len(), 1);
        assert!(hits.iter().all(|hit| hit.paper_id == PaperId::new(1)));
        Ok(())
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
    async fn grounding_local_vectors_find_paraphrases_without_mixing_model_spaces() -> TestResult {
        use store::passages::PassageRepo;

        let mut search = fixture().await?;
        let phrase = "heliospheric plasma";
        let vector = embed_query(&HashEmbedder, TOPIC, "local", phrase)
            .await
            .ok_or("no test vector")?;
        let repo = PassageRepo::new(search.db.clone());
        repo.set_local_embeddings(
            "local",
            &[
                (PassageId::new(1), "solar wind".into()),
                (PassageId::new(3), "solar wind".into()),
            ],
            vec![vector.clone(), vector.clone()],
        )
        .await?;
        repo.set_local_embeddings(
            "other",
            &[(PassageId::new(2), "solar flare".into())],
            vec![vector],
        )
        .await?;
        search.config.local_vector_model = Some("local".into());
        let Retrieval::Hits { passages, .. } = search.retrieve(TOPIC, &[], phrase).await? else {
            return Err("the semantic query must find the wind passage".into());
        };
        let [passage] = passages.as_slice() else {
            return Err("other model or topic leaked".into());
        };
        assert_eq!(passage.passage_id, PassageId::new(1));
        assert_eq!(passage.fts_rank, None);
        assert_eq!(passage.vector_rank, Some(1));
        assert!(matches!(
            search.retrieve(TOPIC, &[PaperId::new(2)], phrase).await?,
            Retrieval::NotRelevant { .. }
        ));

        search
            .db
            .call(|db| {
                db.execute("DELETE FROM passage WHERE id = 1", [])?;
                let count: i64 = db.query_row(
                    "SELECT count(*) FROM passage_local_vector WHERE passage_id = 1",
                    [],
                    |row| row.get(0),
                )?;
                assert_eq!(count, 0);
                Ok(())
            })
            .await?;
        Ok(())
    }

    #[tokio::test]
    async fn semantic_anchor_survives_lexical_crowding_and_rerank() -> TestResult {
        struct Lexical;
        impl Embedder for Lexical {
            fn embed<'a>(
                &'a self,
                r: &'a EmbeddingRequest,
            ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
                HashEmbedder.embed(r)
            }
            fn rerank<'a>(
                &'a self,
                ctx: &'a CallContext,
                _: &'a str,
                text: &'a [&'a str],
            ) -> BoxFuture<'a, Result<llm::traits::Rankings, ModelError>> {
                assert_eq!(text.len(), 24);
                assert!(text.contains(&"heliospheric plasma"));
                Box::pin(async move {
                    Ok(llm::traits::Rankings {
                        scores: text
                            .iter()
                            .map(|s| if s.contains("flare") { 1.0 } else { 0.0 })
                            .collect(),
                        usage: llm::traits::Usage {
                            model: ctx.model.clone(),
                            input_tokens: 1,
                            output_tokens: 0,
                        },
                    })
                })
            }
        }
        let mut search = fixture().await?;
        search.db.call(|db|{
            db.execute("UPDATE passage SET text='heliospheric plasma',char_end=20 WHERE id=1",[])?;
            for n in 10..35 {
                db.execute("INSERT INTO passage(id,paper_id,ordinal,page_start,page_end,char_start,char_end,text,embedding,in_references)
                  SELECT ?1,paper_id,?1,2,2,0,11,text,embedding,0 FROM passage WHERE id=2",[n])?;
            }
            Ok(())
        }).await?;
        search.config.top_n = 5;
        search.config.rerank_model = Some(domain::settings::COHERE_RERANK);
        search.embedder = Arc::new(Lexical);
        let Retrieval::Hits { passages, degraded } =
            search.retrieve(TOPIC, &[], "solar wind").await?
        else {
            return Err("no matches".into());
        };
        assert!(!degraded);
        assert_eq!(passages.len(), 5);
        assert_eq!(
            passages.get(1).map(|p| p.passage_id),
            Some(PassageId::new(1))
        );
        assert_eq!(
            passages
                .iter()
                .map(|p| p.passage_id)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
        assert!(passages.iter().all(|p| matches!(p.paper_id.get(), 1 | 2)));
        let mut ranked = passages;
        ranked.swap(1, 4);
        let order =
            |rows: &[RetrievedPassage]| rows.iter().map(|p| p.passage_id).collect::<Vec<_>>();
        let original = order(&ranked);
        protect_missing_source(&mut ranked, 5, 0.);
        assert_eq!(order(&ranked), original);
        ranked[2].paper_id = ranked[4].paper_id;
        protect_missing_source(&mut ranked, 3, 0.);
        assert_eq!(order(&ranked), original);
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
