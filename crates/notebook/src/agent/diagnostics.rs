//! Explicit opt-in diagnostics for public evaluation. Never enabled by web requests.
use serde_json::Value;
use std::{cell::RefCell, future::Future};

tokio::task_local! {
    static EVENTS: RefCell<Vec<Value>>;
    static REPLAY: ();
}

/// Enable only for a locally stored public benchmark.
pub async fn with_replay<T>(work: impl Future<Output = T>) -> T {
    REPLAY
        .scope((), search::hybrid::observe_ranks(ranks, work))
        .await
}

fn ranks(query: &str, stage: &'static str, rows: &[search::hybrid::RetrievedPassage]) {
    record(|| {
        serde_json::json!({"stage":stage,"query":brief(query),
        "rows":rows.iter().take(256).map(|p|serde_json::json!({
            "paper":p.paper_id.get(),"passage":p.passage_id.get(),"page":p.page_start,
            "start":p.char_start,"end":p.char_end,"fts":p.fts_rank,"dense":p.vector_rank
        })).collect::<Vec<_>>(),"truncated":rows.len()>256})
    })
}

pub(super) fn replay(make: impl FnOnce() -> Value) {
    let _ = REPLAY.try_with(|()| record(make));
}

/// QASPER's formula tokens only describe omissions in the public text adapter.
/// Never infer sharing permissions or tool calls from these markers.
pub(super) fn annotate_gaps(data: &mut Value, mode: super::AdaptiveMode) {
    if mode != super::AdaptiveMode::Witness || REPLAY.try_with(|()| ()).is_err() {
        return;
    }
    let gaps: Vec<_> = data["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| {
            v["quote"]
                .as_str()
                .is_some_and(|s| s.contains("INLINEFORM") || s.contains("DISPLAYFORM"))
        })
        .map(|v| v["id"].clone())
        .collect();
    if !gaps.is_empty() {
        data["extraction"] = serde_json::json!({
            "unresolved_formula_in":gaps,
            "meaning":"INLINEFORM and DISPLAYFORM markers omit the formula. Do not use them as values. Other text remains available."
        });
    }
}

pub(super) fn window(stage: &'static str, visible: &[super::evidence::Excerpt]) {
    replay(|| {
        serde_json::json!({"stage":stage,
        "rows":visible.iter().map(super::evidence::Excerpt::snapshot).collect::<Vec<_>>() })
    })
}

/// Capture only this invocation. The returned records can contain question-specific data.
pub async fn capture<T>(work: impl Future<Output = T>) -> (T, Vec<Value>) {
    EVENTS
        .scope(RefCell::default(), async move {
            let result = work.await;
            (result, EVENTS.with(|events| events.take()))
        })
        .await
}

pub(super) fn record(make: impl FnOnce() -> Value) {
    let _ = EVENTS.try_with(|events| {
        let mut events = events.borrow_mut();
        if events.len() < 96 {
            events.push(make());
        } else if events.len() == 96 {
            events.push(serde_json::json!({"truncated":true}));
        }
    });
}

pub(super) fn brief(text: &str) -> String {
    text.chars().take(512).collect()
}
