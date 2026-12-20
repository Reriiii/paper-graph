//! Map a published quotation back to source paragraphs. Never search by text
//! alone, since the same phrase can occur in multiple sections.
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(serde::Deserialize)]
struct Span {
    id: u64,
    paper: i64,
    passage: i64,
    page: i64,
    start: i64,
    end: i64,
    quote: String,
}

type Paragraph = (i64, i64, String);

pub(super) fn project(trace: &Value, outcome: &str) -> Result<Vec<String>, &'static str> {
    let citations = trace["citations"]
        .as_array()
        .ok_or("missing published citations")?;
    if outcome == "not_found" && citations.is_empty() {
        return Ok(Vec::new());
    }
    if outcome != "answered" || citations.is_empty() {
        return Err("citation count incompatible with outcome");
    }
    let events = trace["decisions"].as_array().ok_or("missing replay")?;
    if events.iter().any(|e| e["truncated"] == true) {
        return Err("incomplete replay");
    }
    let mut history = events.iter().rev();
    let proposal = history
        .find(|e| e.get("candidate").is_some())
        .ok_or("missing proposal")?;
    let ids = proposal["candidate"]["cited_ids"]
        .as_array()
        .ok_or("missing cited IDs")?;
    if ids.len() != citations.len() {
        return Err("published citation count differs from proposal");
    }
    let window = history
        .find(|e| e["stage"] == "window")
        .ok_or("missing reader window")?;
    let spans: Vec<Span> =
        serde_json::from_value(window["rows"].clone()).map_err(|_| "invalid window")?;
    let paragraphs: Vec<Paragraph> =
        serde_json::from_value(trace["paragraphs"].clone()).map_err(|_| "invalid index")?;
    let mut mapped = BTreeSet::new();
    for (id, citation) in ids.iter().zip(citations) {
        let mut matches = spans.iter().filter(|s| Some(s.id) == id.as_u64());
        let span = matches.next().ok_or("unseen citation")?;
        if matches.next().is_some()
            || span.page != 1
            || span.start < 0
            || span.end.checked_sub(span.start) != Some(span.quote.chars().count() as i64)
            || citation["quote"] != span.quote
            || citation["passage_id"] != span.passage
            || citation["paper_id"] != span.paper
        {
            return Err("invalid, ambiguous or non-text citation");
        }
        for (start, end, body) in &paragraphs {
            let lo = span.start.max(*start);
            let hi = span.end.min(*end);
            if lo >= hi {
                continue;
            }
            if *start < 0 || end.checked_sub(*start) != Some(body.trim().chars().count() as i64) {
                return Err("source paragraph length mismatch");
            }
            let part = |text: &str, base: i64| {
                text.chars()
                    .skip((lo - base) as usize)
                    .take((hi - lo) as usize)
                    .collect::<String>()
            };
            let text = part(&span.quote, span.start);
            if text != part(body.trim(), *start) {
                return Err("quote disagrees with source offsets");
            }
            if !text.trim().is_empty() {
                mapped.insert(body.clone());
            }
        }
    }
    Ok(mapped.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn trace() -> Value {
        json!({"paragraphs":[[0,2,"đỏ"],[4,6," 🐟魚 "],[8,10,"đỏ"]],
          "decisions":[{"stage":"window","rows":[{"id":2,"paper":3,"passage":5,"page":1,"start":1,"end":6,"quote":"ỏ\n\n🐟魚"}]},
            {"candidate":{"cited_ids":[2]}}],
          "citations":[{"paper_id":3,"passage_id":5,"quote":"ỏ\n\n🐟魚"}]})
    }

    #[test]
    fn unicode_crossing_and_boundary() {
        let mut t = trace();
        assert_eq!(
            project(&t, "answered"),
            Ok(vec![" 🐟魚 ".into(), "đỏ".into()])
        );
        t["decisions"][0]["rows"][0]["start"] = json!(2);
        t["decisions"][0]["rows"][0]["quote"] = json!("\n\n🐟魚");
        t["citations"][0]["quote"] = json!("\n\n🐟魚");
        assert_eq!(project(&t, "answered"), Ok(vec![" 🐟魚 ".into()]));
    }

    #[test]
    fn stale_or_forged_citations_fail_closed() {
        let mut t = trace();
        t["decisions"][1]["candidate"]["cited_ids"] = json!([4]);
        assert!(project(&t, "answered").is_err());
        t = trace();
        t["paragraphs"][0][2] = json!("đá");
        assert!(project(&t, "answered").is_err());
        assert!(project(&t, "not_found").is_err());
        t["citations"] = json!([]);
        assert_eq!(project(&t, "not_found"), Ok(vec![]));
    }
}
