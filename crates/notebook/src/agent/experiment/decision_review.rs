//! Optional benchmark reviewer. Only a validated, complete proposal can be approved.
use super::{
    AgentOptions, diagnostics,
    evidence::{Excerpt, Proposal},
};
use llm::nvidia::decision::{Probabilities, Rubric};
use serde_json::json;
use std::time::{Duration, Instant};

const RUBRIC: Rubric = &[
    (
        "responsive",
        "Does the proposed answer directly answer the research question about the correct entity and scope, in the requested form? A bare Yes or No can be sufficient.",
    ),
    (
        "complete",
        "Does the answer cover every requested part, group and measurement? Check both sets of excerpts for omissions. A placeholder for a missing value is incomplete.",
    ),
    (
        "supported",
        "Do cited_evidence excerpts alone establish every claim of the answer, including units and totals? Ignore other_evidence for support. Silence cannot justify No. Missing table cells or formula placeholders cannot establish a value.",
    ),
    (
        "contradicted",
        "Does any excerpt in cited_evidence or other_evidence contradict this answer for the same method, group and measurement? Distinguish the study from prior work.",
    ),
];

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Route {
    Approve,
    Investigate,
    DeepReview,
}

fn route(scores: &Probabilities, quick: bool) -> Route {
    let mut positive = true;
    let mut negative = false;
    for (name, _) in RUBRIC {
        let Some(&score) = scores.get(*name).filter(|s| (0.0..=1.0).contains(*s)) else {
            return Route::DeepReview;
        };
        if *name == "contradicted" {
            positive &= score <= 0.10;
            negative |= score >= 0.90;
        } else {
            positive &= score >= 0.90;
            negative |= score <= 0.10;
        }
    }
    if positive {
        Route::Approve
    } else if quick && negative {
        Route::Investigate
    } else {
        Route::DeepReview
    }
}

pub(super) async fn assess(
    options: &AgentOptions,
    question: &str,
    visible: &[Excerpt],
    proposal: &Proposal,
    quick: bool,
) -> Route {
    // A legacy benchmark scorer must never bypass a witness or routed review.
    if options.adaptive == super::AdaptiveMode::Witness || options.lookup.is_some() {
        return Route::DeepReview;
    }
    let Some(model) = &options.decision_reviewer else {
        return Route::DeepReview;
    };
    if proposal.proof.is_empty() {
        return Route::DeepReview;
    }
    let (cited, other): (Vec<_>, Vec<_>) =
        visible.iter().partition(|e| proposal.proof.contains(&e.id));
    let state = json!({"question":question,"answer":proposal.claim,
        "cited_evidence":cited.into_iter().map(Excerpt::data).collect::<Vec<_>>(),
        "other_evidence":other.into_iter().map(Excerpt::data).collect::<Vec<_>>()});
    (options.progress)("decision review");
    // A stalled optional check must leave time for generative review.
    let remaining = options.deadline.saturating_duration_since(Instant::now());
    let limit = (remaining / 4).min(Duration::from_secs(15));
    let result = tokio::time::timeout(limit, model.score(state.to_string(), RUBRIC)).await;
    let Ok(Ok(scores)) = result else {
        let reason = if result.is_err() {
            "review_deadline"
        } else {
            "provider_error"
        };
        diagnostics::record(
            || json!({"stage":"decision_review","quick":quick,"route":"provider_fallback","reason":reason}),
        );
        (options.progress)("decision unavailable, deep review");
        return Route::DeepReview;
    };
    let result = route(&scores, quick);
    if result == Route::DeepReview {
        (options.progress)("decision uncertain, deep review");
    }
    diagnostics::record(
        || json!({"stage":"decision_review","quick":quick,"scores":scores,"route":result}),
    );
    result
}
