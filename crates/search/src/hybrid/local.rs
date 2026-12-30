//! Per-query sparse vectors. Never compare these scores with hosted embeddings.
use super::{
    CandidateFilter, Connection, RankedPassages, RetrievalConfig, RetrievedPassage, VectorHit,
    fuse, keyword_hits, query_terms, terms,
};
use std::collections::{HashMap, HashSet};

fn singular(word: &str) -> &str {
    if word.len() >= 5
        && word.bytes().all(|b| b.is_ascii_alphabetic())
        && !word.ends_with("ss")
        && !word.ends_with("us")
        && !word.ends_with("is")
    {
        word.strip_suffix('s').unwrap_or(word)
    } else {
        word
    }
}

fn tokens(text: &str) -> Vec<String> {
    terms(text)
        .take(1024)
        .map(|s| singular(&s.to_lowercase()).to_owned())
        .collect()
}

pub(super) fn rank(
    db: &Connection,
    filter: &CandidateFilter,
    query: &str,
    config: &RetrievalConfig,
    mut pool: Vec<RetrievedPassage>,
) -> rusqlite::Result<RankedPassages> {
    let raw: Vec<_> = query_terms(query).map(str::to_lowercase).collect();
    // Only alphanumeric tokens enter FTS. A plural variant can reach a row
    // that the original keyword search missed, with identical scope filters.
    let mut literals = Vec::new();
    for term in &raw {
        let root = singular(term);
        if root != term {
            literals.push(format!("\"{root}\""));
        } else if term.len() >= 4
            && term.bytes().all(|b| b.is_ascii_alphabetic())
            && !term.ends_with('s')
        {
            literals.push(format!("\"{term}s\""));
        }
    }
    // Preserve exact BM25 hits. Expanded forms may fill unused slots only.
    pool.truncate(config.top_n);
    if pool.len() < config.top_n {
        for p in keyword_hits(db, filter, &literals.join(" OR "), config.fts_k)? {
            if !pool.iter().any(|hit| hit.passage_id == p.passage_id) {
                pool.push(p);
                if pool.len() == config.top_n {
                    break;
                }
            }
        }
    }
    let query: HashSet<_> = raw.iter().map(|word| singular(word)).collect();
    let docs: Vec<HashSet<_>> = pool
        .iter()
        .map(|p| tokens(&p.text).into_iter().collect())
        .collect();
    // Binary term frequency, smoothed inverse document frequency, cosine.
    let mut df = HashMap::new();
    for doc in &docs {
        for word in doc {
            *df.entry(word.as_str()).or_insert(0usize) += 1;
        }
    }
    let weight = |word: &str| {
        let n = df.get(word).copied().unwrap_or_default();
        (1.0 + ((docs.len() + 1) as f64 / (n + 1) as f64).ln()).powi(2)
    };
    let query_norm = query.iter().map(|w| weight(w)).sum::<f64>().sqrt();
    let mut scored = Vec::new();
    for (p, doc) in pool.iter().zip(&docs) {
        let mut norm = 0.;
        let mut dot = 0.;
        for word in doc {
            let w = weight(word);
            norm += w;
            if query.contains(word.as_str()) {
                dot += w;
            }
        }
        if dot > 0. {
            scored.push(VectorHit {
                cosine: (dot / (query_norm * norm.sqrt())) as f32,
                passage: p.clone(),
            });
        }
    }
    scored.sort_by(|a, b| b.cosine.total_cmp(&a.cosine));
    scored.truncate(config.vector_k);
    Ok(RankedPassages {
        best_cosine: None,
        has_keywords: !pool.is_empty(),
        passages: fuse(pool, scored, config),
    })
}

// Prefer broader coverage and adjacent terms. Preserve prior order on ties.
pub(super) fn rerank(query: &str, passages: &mut [RetrievedPassage]) {
    let words: Vec<_> = query_terms(query)
        .map(|s| singular(&s.to_lowercase()).to_owned())
        .collect();
    if words.len() < 2 {
        return;
    }
    let wanted: HashSet<_> = words.iter().map(String::as_str).collect();
    let pairs: HashSet<_> = words.windows(2).collect();
    passages.sort_by_cached_key(|p| {
        let text = tokens(&p.text);
        let coverage = text
            .iter()
            .map(String::as_str)
            .filter(|word| wanted.contains(word))
            .collect::<HashSet<_>>()
            .len();
        let adjacent = text
            .windows(2)
            .filter(|pair| pairs.contains(pair))
            .collect::<HashSet<_>>()
            .len();
        std::cmp::Reverse((coverage, adjacent))
    });
}
