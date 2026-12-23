//! Ranked passage search for the topic's Search page.

use std::{collections::HashSet, sync::Arc, time::Duration};

use domain::{
    dto::{CharRange, SearchHit},
    error::AppError,
    ids::TopicId,
    search::{SearchFilter, SearchMode, SearchResponse},
};
use llm::traits::Embedder;
use store::{authors::normalize_name, db::Db, topics::TopicRepo};

use crate::hybrid::{CandidateFilter, RetrievalConfig, embed_query, rank_passages};

const MAX_RESULTS: u32 = 50;
const MAX_QUERY_CHARS: usize = 1_000;
const MAX_TERMS: usize = 32;
const SNIPPET_CHARS: usize = 240;
const SNIPPET_CONTEXT: usize = 60;
const EMBEDDING_WAIT: Duration = Duration::from_millis(1_500);

/// Searches a local topic, optionally using a provider to embed the query.
pub struct SearchService {
    db: Db,
    config: RetrievalConfig,
    embedder: Option<Arc<dyn Embedder>>,
}

impl SearchService {
    /// Creates a search service with the same embedding model used for indexing.
    #[must_use]
    pub fn new(db: Db, config: RetrievalConfig, embedder: Option<Arc<dyn Embedder>>) -> Self {
        Self {
            db,
            config,
            embedder,
        }
    }

    /// Explicit keyword search also includes indexed papers during enrichment.
    ///
    /// # Errors
    /// Returns an error for invalid inputs, a missing topic, or a database failure.
    pub async fn search(
        &self,
        topic: TopicId,
        query: &str,
        mode: SearchMode,
        filter: &SearchFilter,
        limit: u32,
    ) -> Result<SearchResponse, AppError> {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > MAX_QUERY_CHARS {
            return Err(AppError::validation(
                "query",
                "Enter 1 to 1,000 characters to search.",
            ));
        }
        if !(1..=MAX_RESULTS).contains(&limit) {
            return Err(AppError::validation("limit", "Request 1 to 50 results."));
        }
        if filter.year_range.is_some_and(|(min, max)| min > max) {
            return Err(AppError::validation(
                "year_range",
                "The start year must come before or equal the end year.",
            ));
        }
        TopicRepo::new(self.db.clone()).get(topic).await?;

        let wait = if self.config.rerank_model.is_some() {
            Duration::from_secs(15)
        } else {
            EMBEDDING_WAIT
        };
        let vector = match (mode, &self.embedder) {
            (SearchMode::Hybrid, Some(embedder)) => {
                // When an interactive request stops waiting, let the metered call record its usage.
                let embedder = embedder.clone();
                let model = self.config.embedding_model.clone();
                let query = query.to_owned();
                let task = tokio::spawn(async move {
                    embed_query(embedder.as_ref(), topic, &model, &query).await
                });
                tokio::time::timeout(wait, task)
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .flatten()
            }
            _ => None,
        };

        let LiteralQuery { expression, words } = LiteralQuery::new(query);
        let filter = CandidateFilter::search(topic, filter, mode);
        let mut config = self.config.clone();
        // Keep the fused pool until we can remove weak vector-only matches.
        config.top_n = config.fts_k.saturating_add(config.vector_k);
        let fallback = (mode == SearchMode::Keyword && !query.contains('"')).then(|| {
            let folded = normalize_name(query);
            let literal = LiteralQuery::new(&folded).expression;
            let question = query
                .contains('?')
                .then(|| crate::hybrid::match_expression(query));
            (literal, question)
        });
        let (ranked, relaxed) = self
            .db
            .call(move |conn| {
                let exact = rank_passages(conn, &filter, &expression, vector.as_deref(), &config)?;
                if exact.passages.is_empty()
                    && let Some((literal, question)) = fallback
                {
                    for alternative in [Some(literal), question].into_iter().flatten() {
                        if alternative.is_empty() || alternative == expression {
                            continue;
                        }
                        let matches = rank_passages(conn, &filter, &alternative, None, &config)?;
                        if !matches.passages.is_empty() {
                            return Ok((matches, true));
                        }
                    }
                }
                Ok((exact, false))
            })
            .await?;
        let mut degraded = mode == SearchMode::Hybrid && ranked.best_cosine.is_none();
        let mut candidates: Vec<_> = ranked
            .passages
            .into_iter()
            .filter(|passage| {
                passage.fts_rank.is_some()
                    || passage
                        .cosine
                        .is_some_and(|score| f64::from(score) >= self.config.refusal_threshold)
            })
            .collect();
        if let Some(model) = self.config.rerank_model
            && mode == SearchMode::Hybrid
            && let Some(embedder) = &self.embedder
        {
            candidates.truncate(24.max(limit as usize));
            degraded |= !tokio::time::timeout(
                wait,
                crate::hybrid::rerank_passages(
                    embedder.as_ref(),
                    model,
                    topic,
                    query,
                    &mut candidates,
                ),
            )
            .await
            .unwrap_or(false);
        }
        let hits = candidates
            .into_iter()
            .take(limit as usize)
            .map(|passage| {
                let (snippet, highlights) = snippet(&passage.text, &words);
                SearchHit {
                    passage_id: passage.passage_id,
                    paper_id: passage.paper_id,
                    paper_title: passage.paper_title,
                    page_start: u32::try_from(passage.page_start).unwrap_or(1),
                    section: passage.section,
                    snippet,
                    highlights,
                    score: passage.score,
                }
            })
            .collect();
        Ok(SearchResponse {
            hits,
            degraded,
            relaxed,
        })
    }
}

struct LiteralQuery {
    expression: String,
    words: HashSet<String>,
}

impl LiteralQuery {
    fn new(query: &str) -> Self {
        let mut clauses = Vec::new();
        let mut words = HashSet::new();
        let mut remaining = MAX_TERMS;
        for (part, input) in query.split('"').enumerate() {
            let terms: Vec<_> = input
                .split(|ch: char| !ch.is_alphanumeric())
                .filter(|word| !word.is_empty())
                .take(remaining)
                .collect();
            words.extend(terms.iter().map(|word| normalize_name(word)));
            remaining -= terms.len();
            // Only alphanumerics can reach FTS5. Quotes supplied by the user delimit phrases.
            if part % 2 == 0 {
                clauses.extend(terms.iter().map(|word| format!("\"{word}\"")));
            } else if !terms.is_empty() {
                clauses.push(format!("\"{}\"", terms.join(" ")));
            }
            if remaining == 0 {
                break;
            }
        }
        Self {
            expression: clauses.join(" AND "),
            words,
        }
    }
}

fn snippet(text: &str, words: &HashSet<String>) -> (String, Vec<CharRange>) {
    let mut offset = 0;
    let mut matches = Vec::new();
    for word in text.split(|ch: char| !ch.is_alphanumeric()) {
        let end = offset + word.chars().count();
        if !word.is_empty() && words.contains(&normalize_name(word)) {
            matches.push(CharRange { start: offset, end });
        }
        offset = end + 1;
    }
    let start = matches
        .first()
        .map_or(0, |range| range.start.saturating_sub(SNIPPET_CONTEXT));
    let mut chars = text.chars().skip(start);
    let prefix = if start > 0 { "…" } else { "" };
    let mut snippet = String::from(prefix);
    snippet.extend(chars.by_ref().take(SNIPPET_CHARS));
    if chars.next().is_some() {
        snippet.push('…');
    }
    let prefix_len = usize::from(start > 0);
    let end = start + SNIPPET_CHARS;
    let highlights = matches
        .into_iter()
        .take_while(|range| range.start < end)
        .map(|range| CharRange {
            start: range.start - start + prefix_len,
            end: range.end.min(end) - start + prefix_len,
        })
        .collect();
    (snippet, highlights)
}
