//! Post-turn diagnostics. A range intersection locates a paragraph, never proves a claim.
use super::{Paragraph, RunError};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn trimmed(raw: &[String]) -> Vec<&str> {
    raw.iter()
        .map(|s| s.trim())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn hit(event: &Value, spans: &[(i64, i64)]) -> Option<bool> {
    if event["truncated"] == true {
        return None;
    }
    for r in event["rows"].as_array()? {
        let (start, end) = (r["start"].as_i64()?, r["end"].as_i64()?);
        if start < 0 || start >= end {
            return None;
        }
        if spans.iter().any(|&(lo, hi)| start < hi && end > lo) {
            return Some(true);
        }
    }
    Some(false)
}

fn location(events: &[Value], spans: &[(i64, i64)], cited: bool) -> Value {
    let at = |name: &str| {
        events
            .iter()
            .find(|e| e["stage"] == name)
            .and_then(|e| hit(e, spans))
    };
    let reads: Vec<_> = events
        .iter()
        .filter(|e| e["stage"] == "window")
        .map(|e| hit(e, spans))
        .collect();
    let hybrid = at("hybrid");
    let selected = at("selected");
    let state = if cited {
        "cited"
    } else if spans.is_empty() {
        "not_in_indexed_text"
    } else if events.iter().any(|e| e["truncated"] == true)
        || reads.is_empty()
        || reads.contains(&None)
    {
        "unknown"
    } else if reads.contains(&Some(true)) {
        "visible_uncited"
    } else if selected == Some(true) {
        "outside_window"
    } else if selected == Some(false) && hybrid == Some(true) {
        "outside_top_k"
    } else if selected == Some(false) && hybrid == Some(false) {
        "outside_candidates"
    } else {
        "unknown"
    };
    json!({"state":state,"hybrid":hybrid,"selected":selected,"windows":reads})
}

pub(super) fn diagnose(
    row: &Value,
    gold: &[Value],
    paragraphs: &[Paragraph],
) -> Result<Value, RunError> {
    let events = row["decisions"].as_array().map_or(&[][..], Vec::as_slice);
    let agreed = gold
        .iter()
        .filter(|a| a["answer"]["unanswerable"] == true)
        .count();
    let mut labels = BTreeSet::new();
    for a in gold {
        if a["answer"]["unanswerable"] != true {
            for item in a["answer"]["evidence"]
                .as_array()
                .ok_or("invalid evidence list")?
            {
                labels.insert(item.as_str().ok_or("bad evidence label")?.trim());
            }
        }
    }
    let cited = row["predicted_evidence"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let locations: Vec<_> = labels
        .iter()
        .map(|label| {
            let spans: Vec<_> = paragraphs
                .iter()
                .filter(|(_, _, s)| s.trim() == *label)
                .map(|(lo, hi, _)| (*lo, *hi))
                .collect();
            let mut loc = location(events, &spans, cited.iter().any(|s| s == *label));
            loc["label"] = json!(label);
            loc["visual"] = json!(label.starts_with("FLOAT SELECTED:"));
            loc["spans"] = json!(spans);
            loc
        })
        .collect();
    let status = match row["outcome"].as_str() {
        Some("answered") if row["mapping_error"] == true => "mapping_error",
        Some("not_found") if agreed == 0 => "refused_on_answerable",
        Some("answered") if agreed == gold.len() => "answered_on_unanswerable",
        Some("answered" | "not_found") if agreed != 0 && agreed != gold.len() => "mixed_labels",
        Some("answered") if row["evidence_f1"] == 0.0 => "no_reference_overlap",
        Some("answered") if row["answer_f1"] == 0.0 => "no_token_overlap",
        Some(s) => s,
        None => "unknown",
    };
    let stop = events.iter().rev().find_map(|e| e["stop"].as_str());
    let last = row["stages"]
        .as_array()
        .and_then(|s| s.last())
        .map(|s| &s["stage"]);
    Ok(json!({"category":status,"stop":stop,"last_stage":last,"locations":locations}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_or_recovered_across_windows() {
        let mut events = vec![
            json!({"stage":"hybrid","rows":[{"start":0,"end":12}]}),
            json!({"stage":"selected","rows":[{"start":0,"end":8}]}),
            json!({"stage":"window","rows":[{"start":0,"end":4}]}),
        ];
        let state =
            |events: &[Value], lo| location(events, &[(lo, lo + 3)], false)["state"].clone();
        assert_eq!(state(&[], 0), "unknown");
        assert_eq!(state(&events, 12), "outside_candidates");
        assert_eq!(state(&events, 8), "outside_top_k");
        assert_eq!(state(&events, 4), "outside_window");
        events.push(json!({"stage":"window","rows":[{"start":8,"end":9}]}));
        assert_eq!(state(&events, 8), "visible_uncited");
        events.push(json!({"truncated":true}));
        assert_eq!(state(&events, 4), "unknown");
    }
}
