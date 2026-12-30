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
    /// Find the closest preceding passage overlapping a table row within
    /// the same ready document and current topic selection.
    ///
    /// # Errors
    /// Returns a storage error if the scoped lookup fails.
    pub async fn overlapping_header(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        row: &RetrievedPassage,
    ) -> Result<Option<RetrievedPassage>, StoreError> {
        let filter = CandidateFilter::new(topic, scope, None, None);
        let (paper, page, start) = (row.paper_id.get(), row.page_start, row.char_start);
        self.db
            .call(move |conn| {
                let sql = format!(
                    "SELECT c.* FROM ({CANDIDATES}) c WHERE c.paper_id=?6
                AND c.page_end=?7 AND c.char_start < ?8 AND c.char_end > ?8
                ORDER BY c.char_start DESC, c.id LIMIT 1"
                );
                let mut statement = conn.prepare(&sql)?;
                let mut hits = statement.query_map(
                    params![
                        filter.topic,
                        filter.paper_ids,
                        filter.author,
                        filter.min_year,
                        filter.max_year,
                        paper,
                        page,
                        start
                    ],
                    read_passage,
                )?;
                Ok(hits.next().transpose()?)
            })
            .await
    }

    /// Return all literal label candidates that fit in a single scoped batch.
    /// A partial set can hide a competing value, so overflow is indeterminate.
    ///
    /// # Errors
    /// Returns a storage error if the index lookup fails.
    pub async fn operand_candidates(
        &self,
        topic: TopicId,
        scope: &[PaperId],
        labels: [&str; 2],
    ) -> Result<Option<Vec<RetrievedPassage>>, StoreError> {
        if scope.len() != 1
            || labels
                .iter()
                .any(|s| s.len() > 96 || !s.chars().any(char::is_alphanumeric))
        {
            return Ok(None);
        }
        let filter = CandidateFilter::new(topic, scope, None, None);
        let expression = labels
            .map(|label| format!("\"{}\"", label.replace('"', "\"\"")))
            .join(" OR ");
        let limit = self.config.top_n.min(SOURCE_LIMIT);
        self.db
            .call(move |conn| {
                let hits = keyword_hits(conn, &filter, &expression, limit + 1)?;
                Ok((hits.len() <= limit).then_some(hits))
            })
            .await
    }

    /// Search only the original clauses whose answers lack validated citations.
    /// Preserve the original source positions of all cited passages.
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
        if limit <= cited.len() || cited.is_empty() || missing.is_empty() || previous.len() > limit
        {
            return Ok(None);
        }
        let queries: Vec<_> = missing
            .iter()
            .filter_map(|part| facets.get(*part))
            .map(|facet| facet.words.clone())
            .collect();
        let filter = CandidateFilter::new(topic, scope, None, None);
        let previous = previous.to_vec();
        let cited = cited.clone();
        Ok(self
            .db
            .call(move |conn| {
                let txn = conn.transaction()?;
                let seen: HashSet<_> = previous.iter().map(|hit| hit.passage_id).collect();
                let mut selected: Vec<_> = previous.iter().cloned().map(Some).collect();
                selected.resize_with(limit, || None);
                let mut free = previous
                    .iter()
                    .enumerate()
                    .filter_map(|(index, hit)| (!cited.contains(&hit.passage_id)).then_some(index))
                    .chain(previous.len()..limit);
                let mut added_ids = HashSet::new();
                let mut added = false;
                for words in queries {
                    let variants = recovery_terms(&words);
                    let expression = match_expression(
                        &variants
                            .iter()
                            .flatten()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" "),
                    );
                    let hits = keyword_hits(&txn, &filter, &expression, CANDIDATES_PER_QUERY)?;
                    let best = best_recovery_hit(hits, &variants, &seen, &added_ids);
                    if let Some(hit) = best {
                        let Some(slot) = free.next().and_then(|index| selected.get_mut(index))
                        else {
                            break;
                        };
                        added_ids.insert(hit.passage_id);
                        *slot = Some(hit);
                        added = true;
                    }
                }
                txn.commit()?;
                Ok(added.then(|| selected.into_iter().flatten().collect()))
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
        let mut queries: Vec<_> = facets.into_iter().map(|facet| facet.words).collect();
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

fn recovery_terms(words: &[String]) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    words
        .iter()
        .filter(|word| seen.insert(word.as_str()))
        .map(|word| {
            let mut variants = vec![word.clone()];
            if word.len() >= 4 && word.bytes().all(|b| b.is_ascii_alphabetic()) {
                if let Some(singular) = word.strip_suffix('s').filter(|base| !base.ends_with('s')) {
                    variants.push(singular.to_owned());
                } else if !word.ends_with('s') {
                    variants.push(format!("{word}s"));
                }
            }
            variants
        })
        .collect()
}

fn best_recovery_hit(
    hits: Vec<RetrievedPassage>,
    variants: &[Vec<String>],
    seen: &HashSet<PassageId>,
    added: &HashSet<PassageId>,
) -> Option<RetrievedPassage> {
    let mut frequencies = vec![0; variants.len()];
    let scored: Vec<_> = hits
        .into_iter()
        .map(|hit| {
            let terms: HashSet<_> = terms(&hit.text).map(str::to_lowercase).collect();
            let matches: Vec<_> = variants
                .iter()
                .enumerate()
                .filter_map(|(index, group)| {
                    group
                        .iter()
                        .any(|word| terms.contains(word))
                        .then_some(index)
                })
                .collect();
            for index in &matches {
                if let Some(frequency) = frequencies.get_mut(*index) {
                    *frequency += 1;
                }
            }
            (hit, matches)
        })
        .collect();
    let limit = scored.len() + 1;
    scored
        .into_iter()
        .filter(|(hit, matches)| {
            matches.len() >= variants.len().min(2)
                && !seen.contains(&hit.passage_id)
                && !added.contains(&hit.passage_id)
        })
        .map(|(hit, matches)| {
            // Terms shared by nearly every candidate (for example "watch") have
            // less discriminating power than the name of a setting or entity.
            let score = matches
                .iter()
                .filter_map(|index| frequencies.get(*index))
                .map(|frequency| limit as f64 / (*frequency as f64 + 1.0))
                .sum::<f64>();
            (score, hit)
        })
        .max_by(|(a, lhs), (b, rhs)| {
            a.total_cmp(b)
                .then_with(|| rhs.passage_id.cmp(&lhs.passage_id))
        })
        .map(|(_, hit)| hit)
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

/// Explicit subquestions for per-claim review. A premise before a semicolon
/// may help retrieval without being a separate question.
#[must_use]
pub fn question_parts(query: &str) -> Vec<&str> {
    if query.contains(';')
        && !query
            .split(';')
            .all(|s| starts_question(&s.to_ascii_lowercase()))
    {
        return Vec::new();
    }
    question_facets(query)
        .into_iter()
        .map(|f| f.clause.trim_end_matches('?'))
        .collect()
}

fn starts_question(text: &str) -> bool {
    let text = text.trim_start();
    if [
        "khi nào ",
        "ở đâu ",
        "vì sao ",
        "tại sao ",
        "làm thế nào ",
        "Ở đâu ",
        "ai đã ",
        "ai là ",
        "bao nhiêu ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return true;
    }
    let text = text.strip_prefix("and ").unwrap_or(text);
    let text = text.strip_prefix("please ").unwrap_or(text);
    let text = if ["according to ", "based on "]
        .iter()
        .any(|prefix| text.starts_with(prefix))
    {
        text.split_once(',')
            .map_or(text, |(_, rest)| rest.trim_start())
    } else {
        text
    };
    text.split(|ch: char| !ch.is_ascii_alphabetic())
        .next()
        .is_some_and(|word| {
            matches!(
                word,
                "how"
                    | "what"
                    | "which"
                    | "who"
                    | "whom"
                    | "whose"
                    | "why"
                    | "when"
                    | "where"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "do"
                    | "does"
                    | "did"
                    | "can"
                    | "could"
                    | "will"
                    | "would"
                    | "should"
                    | "has"
                    | "have"
                    | "had"
                    | "explain"
                    | "compare"
                    | "describe"
                    | "summarize"
                    | "identify"
            )
        })
}

struct QuestionFacet<'a> {
    words: Vec<String>,
    clause: &'a str,
}

/// Extract just the original text of the missing question parts for a follow-up.
#[must_use]
pub fn missing_part_question(question: &str, missing: &[usize]) -> Option<String> {
    let facets = question_facets(question);
    let [first, remaining @ ..] = missing else {
        return None;
    };
    let first_clause = facets.get(*first)?.clause;
    if remaining.is_empty() {
        return Some(first_clause.to_owned());
    }
    missing
        .iter()
        .map(|index| {
            let clause = facets.get(*index)?.clause;
            Some(format!("Part {}: {clause}", index + 1))
        })
        .collect::<Option<Vec<_>>>()
        .map(|lines| lines.join("\n"))
}

fn question_facets(query: &str) -> Vec<QuestionFacet<'_>> {
    // Only split explicit clause separators. Ordinary phrases such as
    // "precision and recall" remain part of the original hybrid query.
    let end = query
        .char_indices()
        .nth(1600)
        .map_or(query.len(), |(index, _)| index);
    let bounded = query.get(..end).unwrap_or_default();
    let lower = bounded.to_ascii_lowercase();
    let mut start = 0;
    let mut clause_start = 0;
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
            .filter_map(|token| {
                let remaining = lower.get(start..)?;
                let (offset, _) = remaining.match_indices(token).find(|(offset, delimiter)| {
                    if *delimiter != "?" {
                        return true;
                    }
                    remaining
                        .get(offset + delimiter.len()..)
                        .is_some_and(|tail| tail.trim().is_empty() || starts_question(tail))
                })?;
                Some((start + offset, *token))
            })
            .min_by_key(|(offset, _)| *offset)
        else {
            break;
        };
        let words = content_words(bounded.get(start..offset).unwrap_or_default())
            .take(16)
            .collect::<Vec<_>>();
        if !words.is_empty() {
            let clause = bounded
                .get(clause_start..offset)
                .unwrap_or_default()
                .trim()
                .trim_end_matches(',');
            facets.push(QuestionFacet { words, clause });
        }
        start = offset + delimiter.len();
        clause_start = if delimiter.starts_with(" and ") {
            offset + " and ".len()
        } else {
            start
        };
    }
    let tail = content_words(bounded.get(start..).unwrap_or_default())
        .take(16)
        .collect::<Vec<_>>();
    if !tail.is_empty() && !facets.iter().any(|facet| facet.words == tail) {
        let clause = bounded.get(clause_start..).unwrap_or_default().trim();
        facets.push(QuestionFacet {
            words: tail,
            clause,
        });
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

#[cfg(test)]
mod facet_tests {
    use super::*;

    #[test]
    fn multipart_review_keeps_premises_and_options_together() {
        for q in [
            "The device is optical; is it waterproof?",
            "Which sensor was used; answer briefly.",
            "Which tool is better? AI or search?",
            "Which sensors measured heat and light?",
            "Which model? Cedar or Birch?",
        ] {
            assert!(question_parts(q).is_empty(), "{q}");
        }
        assert_eq!(
            question_parts("Which model was used and how was it tested?"),
            ["Which model was used", "how was it tested"]
        );
        assert_eq!(
            question_parts("Ai xây dựng? Khi nào thử nghiệm?"),
            ["Ai xây dựng", "Khi nào thử nghiệm"]
        );
        assert_eq!(
            question_parts("Ai đã thử? Ở đâu diễn ra? Vì sao dừng lại?"),
            ["Ai đã thử", "Ở đâu diễn ra", "Vì sao dừng lại"]
        );
    }

    #[test]
    fn instructions_and_options_stay_with_the_question() {
        for question in [
            "How many pages does the guide have? Please give an integer.",
            "Which deployed model has higher recall? Cedar or Birch?",
            "Is the device waterproof? Answer yes or no.",
        ] {
            assert_eq!(question_part_count(question), 1, "{question}");
        }
        let compound = "What model did the study use? How was it evaluated?";
        assert_eq!(question_part_count(compound), 2);
        assert_eq!(
            missing_part_question(compound, &[1]).as_deref(),
            Some("How was it evaluated")
        );
    }
}
