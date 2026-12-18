use super::{EvalResult, Value, identifier, json, qasper};
use std::collections::BTreeMap;

fn count(text: &str) -> Option<u64> {
    let text = text.trim();
    let mut groups = text.split(',');
    let first = groups.next()?;
    if first.is_empty()
        || !first.bytes().all(|b| b.is_ascii_digit())
        || (text.contains(',') && first.len() > 3)
        || !groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    text.replace(',', "").parse().ok()
}

// Accept only the application's two-line count comparison with both
// operands, matching labels, direction and independently checked arithmetic.
fn difference(first: &str, evidence: &str) -> Option<u64> {
    let (a, rest) = first.split_once(" has ")?;
    let (n, rest) = rest.split_once(' ')?;
    let (direction, rest) = rest.split_once(' ')?;
    let (_, b) = rest.rsplit_once(" than ")?;
    let (left, right) = evidence.split_once(", and ")?;
    let left = count(left.strip_prefix(a)?.strip_prefix(" has ")?)?;
    let right = count(right.strip_prefix(b)?.strip_prefix(" has ")?)?;
    let delta = match direction {
        "more" => left.checked_sub(right)?,
        "fewer" => right.checked_sub(left)?,
        _ => return None,
    };
    (count(n)? == delta).then_some(delta)
}

/// Extract without consulting reference answers, types, or annotated pages.
fn normalized(question: &str, raw: &str) -> EvalResult<Value> {
    let mut parts = Vec::new();
    let mut previous = None;
    for line in raw.lines().map(str::trim).filter(|s| !s.is_empty()) {
        // Collapse adjacent repeats only when both text and citations agree.
        if previous.replace(line) == Some(line) {
            continue;
        }
        if line == "Some parts of the question could not be verified in the available passages." {
            continue;
        }
        let cleaned = qasper::clean(line)?.replace(" , ", ", ");
        let part = cleaned
            .trim_start_matches("> ")
            .trim_end_matches('.')
            .trim()
            .trim_matches(['`', '*'])
            .trim();
        if !part.is_empty() {
            parts.push(part.to_owned());
        }
    }
    let result = match parts.as_slice() {
        [only] => {
            let literal = only
                .strip_prefix("The count in the image is **")
                .or_else(|| {
                    only.strip_suffix(" steps")
                        .filter(|_| question.to_ascii_lowercase().contains("how many steps"))
                });
            literal
                .and_then(count)
                .map_or_else(|| only.clone(), |n| n.to_string())
        }
        [first, second] if question.to_ascii_lowercase().contains("how many") => {
            difference(first, second).map_or_else(|| parts.join("\n"), |n| n.to_string())
        }
        _ => parts.join("\n"),
    };
    Ok(json!({"version": "multipart-v1", "answer":result,"parts":parts}))
}

/// Only an explicit refusal can earn abstention credit. Keep infrastructure failures
/// in the denominator even when the corresponding question is unanswerable.
pub(super) fn prepare(input: Vec<Value>, samples: &Value) -> EvalResult<Vec<Value>> {
    let samples = samples
        .as_array()
        .filter(|s| !s.is_empty())
        .ok_or("empty samples array")?;
    let mut predictions = BTreeMap::new();
    for row in input {
        identifier(&row, "outcome")?;
        // In a merged score report "answer" is the reference, not the model text.
        if row.get("raw_answer").is_some() || row.get("answer_format").is_some() {
            return Err("expected raw predictions, found a merged answer record".into());
        }
        let index = row["index"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n < samples.len())
            .ok_or("invalid question index")?;
        if predictions.insert(index, row).is_some() {
            return Err(format!("duplicate prediction for question {index}").into());
        }
    }
    let mut output = Vec::with_capacity(samples.len());
    let mut counts = BTreeMap::new();
    let mut false_abstentions = 0;
    let mut unsupported_attempts = 0;
    let mut exact_answers = 0;
    let mut correct_abstentions = 0;
    let mut answerable = 0;
    for (index, sample) in samples.iter().enumerate() {
        let expected = identifier(sample, "answer")?;
        answerable += usize::from(expected != "Not answerable");
        let doc = identifier(sample, "doc_id")?;
        let mut row = predictions
            .remove(&index)
            .unwrap_or_else(|| json!({"index":index}));
        if row.get("doc_id").is_some_and(|d| d != doc) {
            return Err(format!("document mismatch for question {index}").into());
        }
        let (status, pred) = match row.get("outcome") {
            None if row.as_object().is_some_and(|r| r.len() == 1) => ("missing", None),
            Some(v) if v == "not_found" => {
                false_abstentions += usize::from(expected != "Not answerable");
                ("not_found", Some("Not answerable".to_owned()))
            }
            Some(v) if v == "answered" => {
                unsupported_attempts += usize::from(expected == "Not answerable");
                let answer = identifier(&row, "answer")?;
                let clean = qasper::clean(answer.trim().lines().next().unwrap_or_default())?;
                let direct = clean
                    .trim_end_matches('.')
                    .trim()
                    .trim_matches(['`', '*'])
                    .trim();
                if direct.is_empty() || direct == "NOT_FOUND" {
                    return Err(format!("invalid answered row {index}").into());
                }
                ("answered", Some(direct.to_owned()))
            }
            Some(v)
                if matches!(
                    v.as_str(),
                    Some(
                        "failed"
                            | "request_failed"
                            | "upload_failed"
                            | "processing"
                            | "metadata_only"
                            | "unknown"
                            | "error"
                            | "refused_budget"
                            | "ingestion_or_generation_failure"
                    )
                ) =>
            {
                ("failed", None)
            }
            _ => return Err(format!("invalid outcome at index {index}").into()),
        };
        let hit = match status {
            "not_found" => expected == "Not answerable",
            "answered" => expected != "Not answerable" && pred.as_deref() == Some(expected),
            _ => false,
        };
        *counts.entry(status).or_insert(0usize) += 1;
        exact_answers += usize::from(hit && status == "answered");
        correct_abstentions += usize::from(hit && status == "not_found");
        let object = row.as_object_mut().ok_or("expected prediction object")?;
        for stale in ["score", "pred", "extracted_res"] {
            object.remove(stale);
        }
        row["doc_id"] = json!(doc);
        row["evaluation"] = json!({"status":status,"direct_answer":pred,"exact_match":hit});
        if status == "answered" {
            let mut diagnostic = normalized(
                sample["question"].as_str().unwrap_or_default(),
                identifier(&row, "answer")?,
            )?;
            diagnostic["exact_match"] =
                json!(expected != "Not answerable" && diagnostic["answer"] == expected);
            row["evaluation"]["normalized"] = diagnostic;
        }
        output.push(row);
    }
    println!(
        "{}",
        json!({"selected":samples.len(),"counts":counts,"false_abstentions":false_abstentions,
        "answerable":answerable,"answers_on_unanswerable":unsupported_attempts,
        "exact_answers":exact_answers,"correct_abstentions":correct_abstentions,
        "metric":"strict first-line diagnostic, not official ANLS or F1"})
    );
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_keeps_all_parts_and_recovers_counts_without_labels() -> EvalResult<()> {
        for (question, raw, normalized) in [
            ("How many?", "The count in the image is **2** [S1].", "2"),
            ("How many?", "> 44 [S2]", "44"),
            ("How many steps?", "**2 steps** [S1].", "2"),
            (
                "How many more pairs?",
                "Maple has 12,300 more pairs than Elm [S1, S2].\n\nMaple has 13,300 [S1], and Elm has 1,000 [S2].",
                "12300",
            ),
            ("Which?", "Oak [S1].\n\nBirch [S2].", "Oak\nBirch"),
            ("Which?", "Oak [S1].\n\nOak [S1].", "Oak"),
            ("Which?", "Oak [S1].\n\nOak [S2].", "Oak\nOak"),
            (
                "How many more?",
                "A has 8 more pairs than B [S1, S2].\nA has 9 [S1], and B has 2 [S2].",
                "A has 8 more pairs than B\nA has 9, and B has 2",
            ),
            ("How many?", "12 or 14 [S1].", "12 or 14"),
            ("Which?", "[12, 14] [S1].", "[12, 14]"),
            ("What value?", "42% [S1].", "42%"),
        ] {
            let rows = prepare(
                vec![json!({"index":0,"outcome":"answered","answer":raw})],
                &json!([{"doc_id":"test", "question":question, "answer":"unrelated"}]),
            )?;
            let row = rows.first().ok_or("no row")?;
            assert_eq!(row["answer"], raw);
            assert_eq!(row["evaluation"]["normalized"]["answer"], normalized);
            assert_eq!(row["evaluation"]["normalized"]["exact_match"], false);
        }
        Ok(())
    }

    #[test]
    fn only_an_explicit_refusal_can_score_on_unanswerable() -> EvalResult<()> {
        let sample = json!({"answer":"Not answerable","doc_id":"d"});
        let rows = prepare(
            vec![
                json!({"index":2,"outcome":"not_found","answer":"NOT_FOUND","score":0}),
                json!({"index":1,"outcome":"upload_failed"}),
                json!({"index":3,"outcome":"answered","answer":"Not answerable"}),
            ],
            &json!([sample, sample, sample, sample]),
        )?;
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["evaluation"]["status"], "missing");
        assert_eq!(rows[1]["evaluation"]["status"], "failed");
        assert_eq!(rows[2]["evaluation"]["direct_answer"], "Not answerable");
        assert!(rows[2].get("score").is_none());
        assert_eq!(
            rows.iter()
                .filter(|r| r["evaluation"]["exact_match"] == true)
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn reject_merged_reference_as_prediction() {
        let samples = json!([{"answer":"7","doc_id":"d"}]);
        let merged = json!({"index":0,"outcome":"answered","answer":"7","raw_answer":"4"});
        assert!(prepare(vec![merged], &samples).is_err());
    }

    #[test]
    fn reject_duplicate_and_out_of_range_indices() {
        let samples = json!([{"answer":"7","doc_id":"d"}]);
        let p = json!({"index":0,"outcome":"answered","answer":"7"});
        assert!(prepare(vec![p.clone(), p], &samples).is_err());
        assert!(prepare(vec![json!({"index":1,"outcome":"not_found"})], &samples).is_err());
    }
}
