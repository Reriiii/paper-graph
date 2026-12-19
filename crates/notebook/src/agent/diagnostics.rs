//! Explicit opt-in diagnostics for public evaluation. Never enabled by web requests.
use serde_json::Value;
use std::{cell::RefCell, future::Future};

tokio::task_local! {
    static EVENTS: RefCell<Vec<Value>>;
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
