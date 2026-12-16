use super::{EvalResult, Value, direct_boolean, identifier, json, rewrite_markers};

pub(super) fn unprefix(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix("Answer:").unwrap_or(text).trim()
}

pub(super) fn clean(text: &str) -> EvalResult<String> {
    Ok(rewrite_markers(unprefix(text), |_| Ok(String::new()))?
        .replace(['‐', '‑'], "-")
        .trim()
        .to_owned())
}

pub(super) fn prepare(row: &mut Value) -> EvalResult<String> {
    // The provider replay contract is one direct line followed by explanatory paragraphs.
    // Application exports already have a scored field and may contain multiline answers.
    if row.get("question_id").is_none() {
        let id = identifier(row, "id")?.to_owned();
        let raw = identifier(row, "answer")?.to_owned();
        if row
            .get("finish_reason")
            .is_some_and(|reason| reason != "stop")
        {
            return Err(format!("incomplete provider response for {id}").into());
        }
        row["question_id"] = json!(id);
        row["predicted_answer"] = json!(raw.trim().lines().next().unwrap_or_default());
        row["raw_answer"] = json!(raw);
        row["predicted_evidence"] = json!([]);
        row["evidence_available"] = json!(false);
    }
    let id = identifier(row, "question_id")?.to_owned();
    let evidence = row["predicted_evidence"]
        .as_array()
        .ok_or("missing predicted_evidence")?;
    if evidence.iter().any(|v| !v.is_string()) {
        return Err("invalid evidence paragraph".into());
    }
    let original = row["predicted_answer"]
        .as_str()
        .ok_or("missing predicted_answer")?;
    let text = clean(original)?;
    let short = match row.get("outcome") {
        Some(v) if v == "not_found" => "Unanswerable",
        Some(v) if v != "answered" => return Err(format!("invalid outcome for {id}").into()),
        _ if text.is_empty() => return Err(format!("empty answer for {id}").into()),
        _ if text.eq_ignore_ascii_case("NOT_FOUND") => "Unanswerable",
        _ => direct_boolean(&text).unwrap_or(&text),
    };
    if row.get("raw_answer").is_none() {
        row["raw_answer"] = json!(original);
    }
    row["predicted_answer"] = json!(short);
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_and_application_exports_agree() -> EvalResult<()> {
        for (raw, expected) in [
            ("Answer: NOT_FOUND", "Unanswerable"),
            ("NOT_FOUND", "Unanswerable"),
            ("Answer: No, results [ S2 ]", "No"),
            ("Answer: two‑level【S1】.\n\nMore detail", "two-level."),
            ("3,857 [S1, S3]", "3,857"),
            ("[1, 2] [S2](link)", "[1, 2] [S2](link)"),
            (
                "No studies mention NOT_FOUND.",
                "No studies mention NOT_FOUND.",
            ),
        ] {
            let mut row = json!({"id":"case","answer":raw});
            prepare(&mut row)?;
            assert_eq!(row["predicted_answer"], expected);
            assert_eq!(row["raw_answer"], raw);
            let saved = row.clone();
            prepare(&mut row)?;
            assert_eq!(row, saved);
        }
        Ok(())
    }

    #[test]
    fn outcome_and_paragraphs_are_preserved() -> EvalResult<()> {
        let mut row = json!({"question_id":"q","predicted_answer":"No text available",
            "predicted_evidence":["Original"], "outcome":"not_found"});
        prepare(&mut row)?;
        assert_eq!(row["predicted_answer"], "Unanswerable");
        assert_eq!(row["predicted_evidence"], json!(["Original"]));
        row["outcome"] = json!("error");
        assert!(prepare(&mut row).is_err());
        Ok(())
    }
}
