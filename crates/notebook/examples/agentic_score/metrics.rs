//! Shared QASPER answer and evidence F1. Score against the best reference per metric.
use serde_json::Value;
fn refs(a: &Value) -> String {
    if a["unanswerable"] == true {
        return "Unanswerable".into();
    }
    if let Some(s) = a["extractive_spans"].as_array().filter(|s| !s.is_empty()) {
        return s
            .iter()
            .map(|v| v.as_str().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(", ");
    }
    if let Some(s) = a["free_form_answer"].as_str().filter(|s| !s.is_empty()) {
        return s.into();
    }
    if a["yes_no"] == true {
        "Yes".into()
    } else {
        "No".into()
    }
}
fn tokens(s: &str) -> Vec<String> {
    let clean = s
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_ascii_punctuation())
        .collect::<String>();
    let mut result = String::new();
    let mut token = String::new();
    for c in clean.chars().chain([' ']) {
        if c.is_alphanumeric() {
            token.push(c);
        } else {
            if !matches!(token.as_str(), "a" | "an" | "the") {
                result.push_str(&token);
            } else {
                result.push(' ');
            }
            token.clear();
            result.push(c);
        }
    }
    result.split_whitespace().map(str::to_owned).collect()
}
fn f1(pred: &str, gold: &str) -> f64 {
    let mut p = tokens(pred);
    let g = tokens(gold);
    let denom = p.len() + g.len();
    if denom == 0 {
        return 0.;
    }
    let mut same = 0;
    for word in g {
        if let Some(idx) = p.iter().position(|x| x == &word) {
            same += 1;
            p.swap_remove(idx);
        }
    }
    2. * same as f64 / denom as f64
}
pub(super) fn score(p: &Value, gold: &[Value]) -> [f64; 2] {
    let mut best = [0f64; 2];
    let answer = p["predicted_answer"].as_str().unwrap_or_default();
    let none = vec![];
    let predicted = p["predicted_evidence"].as_array().unwrap_or(&none);
    for v in gold {
        let a = &v["answer"];
        best[0] = best[0].max(f1(answer, &refs(a)));
        let empty = vec![];
        let paragraphs = if a["unanswerable"] == true {
            &empty
        } else {
            a["evidence"].as_array().unwrap_or(&empty)
        };
        let denom = predicted.len() + paragraphs.len();
        let overlap = predicted
            .iter()
            .filter(|s| paragraphs.contains(s))
            .filter_map(Value::as_str)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        best[1] = best[1].max(if denom == 0 {
            1.
        } else {
            2. * overlap as f64 / denom as f64
        });
    }
    best
}
