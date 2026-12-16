use super::{EvalResult, Value, identifier, json, qasper};
use std::collections::BTreeMap;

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
