//! Topic evidence and its original locations.

use serde::{Deserialize, Serialize};

use crate::ids::{PaperId, PassageId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceSource {
    pub passage: PassageId,
    pub paper: PaperId,
    pub title: String,
    pub first_page: i64,
    pub last_page: i64,
    pub excerpt: String,
    pub has_pdf: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedResult {
    pub source: PassageId,
    pub dataset: String,
    pub metric: String,
    pub method: Option<String>,
    pub value: String,
    pub conditions: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResultRelation {
    SameValue,
    DifferentValues,
    DifferentConditions,
    IncompleteContext,
    DifferentMethods,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultComparison {
    pub left: ReportedResult,
    pub right: ReportedResult,
    pub relation: ResultRelation,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceGraph {
    pub sources: Vec<EvidenceSource>,
    pub results: Vec<ReportedResult>,
    pub comparisons: Vec<ResultComparison>,
    pub limited: bool,
}
