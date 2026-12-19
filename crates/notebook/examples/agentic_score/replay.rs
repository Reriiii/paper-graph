//! Offline replay of the observed text windows. An overlap measures availability,
//! not entailment. Reference annotations are joined only after inference.
use super::{Err, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Coverage {
    counts: BTreeMap<&'static str, (usize, usize)>,
}

#[derive(serde::Deserialize)]
struct Span {
    start: i64,
    end: i64,
    page: i64,
    id: Option<u64>,
    quote: Option<String>,
}

type Paragraph = (i64, i64, String);

fn overlaps<'a, 'b>(
    paragraphs: &'a [Paragraph],
    rows: impl Iterator<Item = &'b Span>,
) -> BTreeSet<&'a str> {
    rows.filter(|s| s.page == 1 && s.start >= 0 && s.end > s.start)
        .flat_map(|s| {
            paragraphs
                .iter()
                .filter(move |(start, end, _)| *start < s.end && *end > s.start)
        })
        .map(|(_, _, text)| text.as_str())
        .collect()
}

impl Coverage {
    pub(super) fn inspect(&mut self, id: &str, p: &Value, gold: &[Value]) -> Result<(), Err> {
        let trace = &p["trace"];
        let paragraphs: Vec<Paragraph> = serde_json::from_value(trace["paragraphs"].clone())?;
        let events = trace["decisions"].as_array().ok_or("no recorded events")?;
        let refs: BTreeSet<_> = gold
            .iter()
            .map(|v| &v["answer"])
            .filter(|a| a["unanswerable"] == false)
            .filter_map(|a| a["evidence"].as_array())
            .flatten()
            .filter_map(Value::as_str)
            .filter(|text| paragraphs.iter().any(|(_, _, body)| body == text))
            .collect();
        let mut visible = Vec::new();
        let mut first = BTreeSet::new();
        let mut steps = Vec::new();
        let mut cited = BTreeSet::new();
        for event in events {
            if event["truncated"] == true {
                return Err("incomplete replay trace".into());
            }
            if let Some(candidate) = event.get("candidate") {
                let ids = candidate["cited_ids"].as_array().ok_or("missing ids")?;
                let mut chosen = Vec::new();
                for raw in ids {
                    let n = raw.as_u64().ok_or("invalid id")?;
                    let row = visible
                        .iter()
                        .find(|s: &&Span| s.id == Some(n))
                        .ok_or("unseen citation")?;
                    chosen.push(row);
                }
                cited = overlaps(&paragraphs, chosen.into_iter());
                steps.push(format!("proposal{}", candidate["cited_ids"]));
                continue;
            }
            let stage = match event["stage"].as_str() {
                Some("hybrid") => "hybrid",
                Some("selected") => "selected",
                Some("window") => "window",
                _ => {
                    if let Some(op) = event["action"]
                        .as_str()
                        .or(event["verdict"].as_str())
                        .or(event["stage"].as_str())
                    {
                        steps.push(op.to_string());
                    }
                    continue;
                }
            };
            let rows: Vec<Span> = serde_json::from_value(event["rows"].clone())?;
            if stage == "window"
                && rows.iter().any(|s| {
                    s.quote.as_ref().is_none_or(|q| {
                        Some(q.chars().count() as i64) != s.end.checked_sub(s.start)
                    })
                })
            {
                return Err("invalid recorded span".into());
            }
            let available = overlaps(&paragraphs, rows.iter());
            let hit = available.intersection(&refs).count();
            steps.push(format!("{stage}({}/{})", hit, refs.len()));
            if !refs.is_empty() && first.insert(stage) {
                self.add(stage, hit > 0);
            }
            if stage == "window" {
                visible = rows;
            }
        }
        if p["outcome"] != "answered" {
            cited.clear();
        }
        let cited_hits = cited.intersection(&refs).count();
        if !refs.is_empty() && p["outcome"] == "answered" {
            self.add("published_spans", cited_hits > 0);
        }
        println!(
            "replay {id} {} cited_hits={cited_hits} refs={}",
            steps.join(" -> "),
            refs.len()
        );
        Ok(())
    }

    fn add(&mut self, stage: &'static str, hit: bool) {
        let entry = self.counts.entry(stage).or_default();
        entry.0 += usize::from(hit);
        entry.1 += 1;
    }

    pub(super) fn report(&self) {
        for (stage, (hits, n)) in &self.counts {
            println!("reference_paragraph_hit stage={stage} questions={hits}/{n}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn replay_uses_half_open_ranges_and_current_window() -> Result<(), Err> {
        let mut p = json!({"outcome":"answered","trace":{"paragraphs":[[0,2,"ab"],[4,6,"cd"]],
            "decisions":[{"stage":"hybrid","rows":[{"start":0,"end":4,"page":1}]},
                {"stage":"window","rows":[{"id":3,"start":4,"end":6,"page":1,"quote":"cd"}]},
                {"candidate":{"cited_ids":[3]}}]}});
        let gold = [json!({"answer":{"unanswerable":false,"evidence":["cd"]}})];
        let mut replay = Coverage::default();
        replay.inspect("test", &p, &gold)?;
        assert_eq!(replay.counts.get("hybrid"), Some(&(0, 1)));
        assert_eq!(replay.counts.get("published_spans"), Some(&(1, 1)));
        p["trace"]["decisions"][2]["candidate"]["cited_ids"] = json!([4]);
        assert!(replay.inspect("test", &p, &gold).is_err());
        Ok(())
    }
}
