//! Request and response types shared by passage search and the browser.

use serde::{Deserialize, Serialize};

use crate::{dto::SearchHit, ids::PaperId};

/// Ranking strategy for a passage search.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SearchMode {
    /// Combines keyword and semantic ranking when embeddings are available.
    #[default]
    Hybrid,
    /// Searches literal terms and quoted phrases without a model call.
    Keyword,
}

/// Optional filters applied before selecting ranking candidates.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilter {
    /// Restricts the search to selected papers in the topic.
    pub paper_ids: Option<Vec<PaperId>>,
    /// Matches a normalized author-name prefix.
    pub author: Option<String>,
    /// Inclusive minimum and maximum publication years.
    pub year_range: Option<(i32, i32)>,
}

/// Ranked results and the availability of hybrid search for the request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResponse {
    /// Matching passages in descending relevance order.
    pub hits: Vec<SearchHit>,
    /// Hybrid search could not use vectors or the configured reranker.
    pub degraded: bool,
    /// No exact keyword match was found, so some terms or accents were relaxed.
    #[serde(default)]
    pub relaxed: bool,
}
