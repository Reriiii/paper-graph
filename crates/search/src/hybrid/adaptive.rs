//! Bounded evidence selection for compound questions and recovery.

use std::collections::{HashMap, HashSet};

use domain::ids::{PaperId, PassageId, TopicId};
use rusqlite::{Connection, params};
use store::db::StoreError;

use super::{
    CANDIDATES, CandidateFilter, GraphRetrieval, Retrieval, RetrievedPassage, Retriever, STOP,
    SearchError, keyword_hits, match_expression, read_passage, terms,
};

const SOURCE_LIMIT: usize = 10;
const FACET_LIMIT: usize = 3;
const CANDIDATES_PER_QUERY: usize = 24;
const NEIGHBOR_ANCHORS: usize = 2;
const QUERY_GLUE: &[&str] = &[
    "also", "can", "could", "did", "do", "does", "give", "list", "report", "show", "tell", "their",
    "this", "those", "were", "would",
];

impl Retriever {
    /// Search only the original clauses whose answers lack validated citations.
    /// Preserve cited passages ahead of newly retrieved candidates.
    ///
    /// # Errors
    /// Returns a storage error when the scoped search fails.
    pub async fn recover_parts(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        question: &str,
        previous: &[RetrievedPassage],
        cited: &HashSet<PassageId>,
        missing: &[usize],
    ) -> Result<Option<Vec<RetrievedPassage>>, SearchError> {
        let facets = question_facets(question);
        let limit = self.config.top_n.min(SOURCE_LIMIT);
        let mut selected: Vec<_> = previous
            .iter()
            .filter(|hit| cited.contains(&hit.passage_id))
            .cloned()
            .collect();
        if limit <= selected.len() || selected.is_empty() || missing.is_empty() {
            return Ok(None);
        }
        let queries: Vec<_> = missing
            .iter()
            .filter_map(|part| facets.get(*part))
            .cloned()
            .collect();
        let filter = CandidateFilter::new(topic, scope, None, None);
        let previous = previous.to_vec();
        Ok(self
            .db
            .call(move |conn| {
                let txn = conn.transaction()?;
                let seen: HashSet<_> = previous.iter().map(|hit| hit.passage_id).collect();
                let mut used: HashSet<_> = selected.iter().map(|hit| hit.passage_id).collect();
                let mut added = false;
                for words in queries {
                    if selected.len() == limit {
                        break;
                    }
                    let expression = match_expression(&words.join(" "));
                    let hits = keyword_hits(&txn, &filter, &expression, CANDIDATES_PER_QUERY)?;
                    let best = hits
                        .into_iter()
                        .filter(|hit| {
                            !seen.contains(&hit.passage_id) && !used.contains(&hit.passage_id)
                        })
                        .filter_map(|hit| {
                            let terms: HashSet<_> =
                                terms(&hit.text).map(str::to_lowercase).collect();
                            let overlap = words
                                .iter()
                                .filter(|word| terms.contains(*word))
                                .collect::<HashSet<_>>()
                                .len();
                            (overlap >= words.len().min(2)).then_some((overlap, hit))
                        })
                        .max_by(|(a, lhs), (b, rhs)| {
                            a.cmp(b).then_with(|| rhs.passage_id.cmp(&lhs.passage_id))
                        });
                    if let Some((_, hit)) = best {
                        used.insert(hit.passage_id);
                        selected.push(hit);
                        added = true;
                    }
                }
                txn.commit()?;
                let remaining = limit.saturating_sub(selected.len());
                selected.extend(
                    previous
                        .into_iter()
                        .filter(|hit| used.insert(hit.passage_id))
                        .take(remaining),
                );
                Ok(added.then_some(selected))
            })
            .await?)
    }

    /// Enrich the initial results or assemble fresh evidence for one recovery attempt.
    /// Returns whether the set of evidence changed.
    ///
    /// # Errors
    /// Returns a storage error if the current index cannot be read.
    pub async fn augment_evidence(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        query: &str,
        result: &mut GraphRetrieval,
        recovery: bool,
    ) -> Result<bool, SearchError> {
        let facets = question_facets(query);
        let protected = result.detailed_comparison || result.comparison_papers.is_some();
        let assisted = result.assisted;
        if !recovery && (protected || facets.is_empty()) {
            return Ok(false);
        }
        let limit = self.config.top_n.min(SOURCE_LIMIT);
        if limit == 0 {
            return Ok(false);
        }
        let previous: &[_] = match &result.retrieval {
            Retrieval::Hits { passages, .. } => passages,
            Retrieval::NotRelevant { .. } if !recovery => return Ok(false),
            Retrieval::NotRelevant { .. } => &[],
        };
        let unique = previous
            .iter()
            .map(|hit| hit.passage_id)
            .collect::<HashSet<_>>();
        let seed = previous.to_vec();
        let filter = CandidateFilter::new(topic, scope, None, None);
        let mut queries = facets;
        if recovery {
            queries.push(content_words(query).take(32).collect());
        }
        let facet_count = queries.len();
        let selected = self
            .db
            .call(move |conn| {
                assemble(
                    conn,
                    &filter,
                    seed,
                    queries,
                    limit,
                    recovery,
                    protected || assisted,
                )
            })
            .await?;
        let changed = selected.iter().any(|hit| !unique.contains(&hit.passage_id));
        tracing::debug!(
            recovery,
            missing_initial_evidence = recovery && unique.is_empty(),
            facet_count,
            before = unique.len(),
            after = selected.len(),
            changed,
            "assembled chat evidence"
        );
        if changed {
            let degraded = matches!(&result.retrieval, Retrieval::Hits { degraded: true, .. });
            result.retrieval = Retrieval::Hits {
                passages: selected,
                degraded,
            };
        }
        Ok(changed)
    }
}

fn content_words(text: &str) -> impl Iterator<Item = String> + '_ {
    terms(text)
        .map(str::to_lowercase)
        .filter(|word| !STOP.contains(&word.as_str()) && !QUERY_GLUE.contains(&word.as_str()))
}

/// Count explicit question parts using the same separators as evidence retrieval.
pub fn question_part_count(query: &str) -> usize {
    question_facets(query).len().max(1)
}

fn question_facets(query: &str) -> Vec<Vec<String>> {
    // Only split explicit clause separators. Ordinary phrases such as
    // "precision and recall" remain part of the original hybrid query.
    let bounded: String = query.chars().take(1600).collect();
    let lower = bounded.to_ascii_lowercase();
    let mut start = 0;
    let mut facets = Vec::new();
    const SEPARATORS: &[&str] = &[
        "?",
        ";",
        " and how ",
        " and what ",
        " and which ",
        " and why ",
        " and when ",
    ];
    while facets.len() + 1 < FACET_LIMIT {
        let Some((offset, delimiter)) = SEPARATORS
            .iter()
            .filter_map(|token| lower.get(start..)?.find(token).map(|n| (start + n, *token)))
            .min_by_key(|(offset, _)| *offset)
        else {
            break;
        };
        let words = content_words(bounded.get(start..offset).unwrap_or_default())
            .take(16)
            .collect::<Vec<_>>();
        if !words.is_empty() {
            facets.push(words);
        }
        start = offset + delimiter.len();
    }
    let tail = content_words(bounded.get(start..).unwrap_or_default())
        .take(16)
        .collect::<Vec<_>>();
    if !tail.is_empty() && !facets.contains(&tail) {
        facets.push(tail);
    }
    if facets.len() < 2 {
        facets.clear();
    }
    facets
}

fn assemble(
    conn: &Connection,
    filter: &CandidateFilter,
    seed: Vec<RetrievedPassage>,
    queries: Vec<Vec<String>>,
    limit: usize,
    recovery: bool,
    preserve: bool,
) -> Result<Vec<RetrievedPassage>, StoreError> {
    let existing: HashSet<_> = seed.iter().map(|hit| hit.passage_id).collect();
    let mut scores = HashMap::new();
    let mut candidates = HashMap::new();
    let mut chosen = Vec::new();
    // Preserve the leading graph anchor and the leading hit for each represented paper
    // in protected comparisons before adding recovery evidence.
    if preserve {
        let mut represented = HashSet::new();
        for hit in seed
            .iter()
            .filter(|hit| represented.insert(hit.paper_id))
            .take(limit.div_ceil(2))
        {
            chosen.push(hit.clone());
        }
    }
    for (index, hit) in seed.into_iter().enumerate() {
        scores.insert(hit.passage_id, 1.0 / (24.0 + index as f64));
        candidates.insert(hit.passage_id, hit);
    }
    let mut leaders = Vec::new();
    for words in queries {
        let expression = match_expression(&words.join(" "));
        let mut hits = keyword_hits(conn, filter, &expression, CANDIDATES_PER_QUERY)?;
        hits.sort_by_cached_key(|hit| {
            let text_terms: HashSet<_> = terms(&hit.text).map(str::to_lowercase).collect();
            let overlap = words
                .iter()
                .filter(|word| text_terms.contains(*word))
                .count();
            std::cmp::Reverse(overlap)
        });
        if let Some(hit) = hits.first() {
            leaders.push(hit.clone());
        }
        for (index, hit) in hits.into_iter().enumerate() {
            *scores.entry(hit.passage_id).or_default() += 1.0 / (24.0 + index as f64);
            candidates.entry(hit.passage_id).or_insert(hit);
        }
    }
    let mut ranked: Vec<_> = candidates
        .into_values()
        .map(|mut hit| {
            hit.score = scores.get(&hit.passage_id).copied().unwrap_or_default();
            hit
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.passage_id.get().cmp(&b.passage_id.get()))
    });
    let mut used: HashSet<_> = chosen.iter().map(|hit| hit.passage_id).collect();
    // Keep the best original or fused anchor, then give each explicit facet a slot.
    for hit in ranked.first().into_iter().chain(&leaders) {
        if chosen.len() < limit && used.insert(hit.passage_id) {
            chosen.push(hit.clone());
        }
    }

    let anchors: Vec<_> = chosen.iter().take(NEIGHBOR_ANCHORS).cloned().collect();
    for anchor in anchors {
        if chosen.len() == limit {
            break;
        }
        if let Some(hit) = adjacent_passage(conn, filter, &anchor, &used, &existing, recovery)? {
            used.insert(hit.passage_id);
            chosen.push(hit);
        }
    }
    if recovery
        && chosen.len() < limit
        && let Some(hit) = ranked
            .iter()
            .find(|hit| !existing.contains(&hit.passage_id) && !used.contains(&hit.passage_id))
    {
        used.insert(hit.passage_id);
        chosen.push(hit.clone());
    }
    let remaining = limit.saturating_sub(chosen.len());
    chosen.extend(
        ranked
            .into_iter()
            .filter(|hit| used.insert(hit.passage_id))
            .take(remaining),
    );
    Ok(chosen)
}

fn adjacent_passage(
    conn: &Connection,
    filter: &CandidateFilter,
    anchor: &RetrievedPassage,
    used: &HashSet<PassageId>,
    existing: &HashSet<PassageId>,
    recovery: bool,
) -> Result<Option<RetrievedPassage>, StoreError> {
    let sql = format!(
        "SELECT c.* FROM ({CANDIDATES}) c WHERE c.paper_id=?6 AND c.section IS ?7
         AND c.id != ?8 AND c.char_start BETWEEN ?9 AND ?10 AND c.page_start <= ?11
         AND c.page_end >= ?12 ORDER BY abs(c.char_start - ?13), c.id LIMIT 4"
    );
    let mut statement = conn.prepare(&sql)?;
    let nearby = statement.query_map(
        params![
            filter.topic,
            filter.paper_ids,
            filter.author,
            filter.min_year,
            filter.max_year,
            anchor.paper_id.get(),
            anchor.section,
            anchor.passage_id.get(),
            anchor.char_start.saturating_sub(2400),
            anchor.char_end.saturating_add(800),
            anchor.page_end.saturating_add(1),
            anchor.page_start.saturating_sub(1),
            anchor.char_start
        ],
        read_passage,
    )?;
    for candidate in nearby {
        let candidate = candidate?;
        if !used.contains(&candidate.passage_id)
            && (!recovery || !existing.contains(&candidate.passage_id))
        {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}
