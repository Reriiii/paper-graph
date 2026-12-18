//! Score a complete or interrupted QASPER diagnostic. Missing rows score zero.
//! Usage: agentic_score OFFSET PAPER_COUNT PREDICTIONS.jsonl [MORE_SHARDS...]
use serde_json::Value;
use std::{collections::BTreeMap, fs};
type Rows = BTreeMap<String, Value>;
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
fn score(p: &Value, gold: &[Value]) -> [f64; 2] {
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
type Err = Box<dyn std::error::Error>;
fn rows(path: &str) -> Result<Rows, Err> {
    let mut r = Rows::new();
    for line in fs::read_to_string(path)?.lines() {
        let v: Value = serde_json::from_str(line)?;
        let k = v["question_id"].as_str().ok_or("missing id")?.to_string();
        if r.insert(k, v).is_some() {
            return Err("duplicate".into());
        }
    }
    Ok(r)
}

fn main() -> Result<(), Err> {
    let mut args = std::env::args().skip(1);
    let offset: usize = args.next().ok_or("missing offset")?.parse()?;
    let count: usize = args.next().ok_or("missing count")?.parse()?;
    let docs: Rows =
        serde_json::from_slice(&fs::read("data/benchmarks/qasper/qasper-test-v0.3.json")?)?;
    if count == 0 || offset.saturating_add(count) > docs.len() {
        return Err("invalid paper range".into());
    }
    let mut predictions = Rows::new();
    for path in args {
        for (id, p) in rows(&path)? {
            if predictions.insert(id, p).is_some() {
                return Err("overlapping shards".into());
            }
        }
    }
    if predictions.is_empty() {
        return Err("no predictions".into());
    }
    let mut total = 0u32;
    let mut refused = 0;
    let mut answered = 0;
    let mut missing = 0;
    let mut positive = 0;
    let mut declined = 0;
    let mut answer = 0.;
    let mut evidence = 0.;
    for doc in docs.values().skip(offset).take(count) {
        for q in doc["qas"].as_array().ok_or("missing questions")? {
            let id = q["question_id"].as_str().ok_or("missing question ID")?;
            let gold = q["answers"]
                .as_array()
                .filter(|a| !a.is_empty())
                .ok_or("missing answers")?;
            let answerable = gold.iter().all(|v| v["answer"]["unanswerable"] == false);
            total += 1;
            positive += i32::from(answerable);
            let Some(p) = predictions.remove(id) else {
                missing += 1;
                println!("{id} missing 0 0");
                continue;
            };
            if p["trace"]["question"] != q["question"]
                || !p["predicted_evidence"].is_array()
                || !p["predicted_answer"].is_string()
            {
                return Err("question or prediction mismatch".into());
            }
            match p["outcome"].as_str() {
                Some("answered") => answered += 1,
                Some("not_found") => {
                    refused += 1;
                    declined += i32::from(answerable);
                }
                _ => return Err("invalid outcome".into()),
            }
            let [a, b] = score(&p, gold);
            answer += a;
            evidence += b;
            println!("{id} {} {a:.6} {b:.6}", p["outcome"]);
        }
    }
    if !predictions.is_empty() || total == 0 {
        return Err("wrong evaluation slice".into());
    }
    println!(
        "n={total} answered={answered} abstained={refused} errors={missing} refused_on_answerable={declined}/{positive} answer_f1={:.3} evidence_f1={:.3}",
        answer * 100. / f64::from(total),
        evidence * 100. / f64::from(total)
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn references_and_abstentions_follow_diagnostic_conventions() {
        let gold = [json!({"answer":{"unanswerable":false,"yes_no":true,"evidence":["one"]}})];
        let yes = json!({"predicted_answer":"Yes.","predicted_evidence":["one","two"]});
        assert_eq!(score(&yes, &gold), [1., 2. / 3.]);
        let no = json!({"predicted_answer":"Unanswerable","predicted_evidence":[]});
        assert_eq!(score(&no, &gold), [0., 0.]);
        assert_eq!(
            score(&no, &[json!({"answer":{"unanswerable":true}})]),
            [1., 1.]
        );
    }
}
