//! Score service availability separately, even for a run with zero predictions.
use super::{BTreeMap, Err, Rows, Value};
use std::{
    fs::File,
    io::{BufRead, BufReader},
};

#[derive(Default)]
struct Attempts {
    first: Option<String>,
    pending: bool,
    saved: bool,
    count: usize,
}

impl Attempts {
    fn record(&mut self, status: &str) -> Result<(), Err> {
        if self.saved {
            return Err("attempt after saved checkpoint".into());
        }
        let terminal = matches!(
            status,
            "saved"
                | "failed"
                | "projection_error"
                | "reader_context_too_large"
                | "audit_context_too_large"
                | "incomplete_index"
                | "incomplete_paragraphs"
                | "empty_context"
        );
        if terminal {
            if !self.pending {
                return Err("completion without start".into());
            }
            self.pending = false;
            self.saved = status == "saved";
            self.first.get_or_insert_with(|| status.to_owned());
        } else {
            if !matches!(
                status,
                "started"
                    | "session_deadline"
                    | "paper_error"
                    | "no_text_references"
                    | "visual_reference"
                    | "unmatched_reference"
                    | "ambiguous_reference"
            ) {
                return Err("unknown attempt status".into());
            }
            if self.pending {
                self.first.get_or_insert_with(|| "interrupted".into());
            }
            self.pending = status == "started";
            self.count += 1;
            if !self.pending {
                self.first.get_or_insert_with(|| status.to_owned());
            }
        }
        Ok(())
    }
}

pub(super) fn report(
    docs: &Rows,
    offset: usize,
    count: usize,
    split: &str,
    path: &str,
) -> Result<(), Err> {
    let mut questions = BTreeMap::new();
    for doc in docs.values().skip(offset).take(count) {
        for q in doc["qas"].as_array().ok_or("missing questions")? {
            questions.insert(
                q["question_id"].as_str().ok_or("missing ID")?,
                Attempts::default(),
            );
        }
    }
    let dataset = super::identity::fingerprint(&super::identity::corpus(split))?;
    let mut identity = None;
    let mut index_errors = 0;
    let mut http = BTreeMap::<u64, usize>::new();
    for line in BufReader::new(File::open(path)?).lines() {
        let event: Value = serde_json::from_str(&line?)?;
        let run = &event["run"];
        if run["split"] != split
            || run["dataset"] != dataset
            || run["executable"].as_str().is_none_or(str::is_empty)
            || run["arm"].as_str().is_none_or(str::is_empty)
            || identity.get_or_insert_with(|| run.clone()) != run
        {
            return Err("inconsistent attempt identity".into());
        }
        for sample in event["timing"]["samples"].as_array().into_iter().flatten() {
            for code in sample["http_statuses"].as_array().into_iter().flatten() {
                *http
                    .entry(code.as_u64().ok_or("invalid HTTP code")?)
                    .or_default() += 1;
            }
        }
        let status = event["status"].as_str().ok_or("missing attempt status")?;
        if matches!(status, "indexed" | "index_failed") {
            index_errors += usize::from(status == "index_failed");
            continue;
        }
        let id = event["question_id"].as_str().ok_or("missing attempt ID")?;
        questions
            .get_mut(id)
            .ok_or("foreign attempt")?
            .record(status)?;
    }
    let mut outcomes = BTreeMap::<&str, usize>::new();
    let mut retries = 0;
    let mut saved = 0;
    for state in questions.values() {
        let first = state.first.as_deref().unwrap_or(if state.pending {
            "interrupted"
        } else {
            "unattempted"
        });
        *outcomes.entry(first).or_default() += 1;
        retries += state.count.saturating_sub(1);
        saved += usize::from(state.saved);
    }
    println!(
        "requested={} first={outcomes:?} repeat_attempts={retries} final_saved={saved} index_errors={index_errors} http={http:?}",
        questions.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_never_erases_failed_or_interrupted_first_attempt() -> Result<(), Err> {
        assert!(Attempts::default().record("saved").is_err());
        assert!(Attempts::default().record("unknown").is_err());
        for (sequence, first) in [
            (vec!["started", "failed", "started", "saved"], "failed"),
            (vec!["started", "started", "saved"], "interrupted"),
            (vec!["paper_error", "started", "saved"], "paper_error"),
        ] {
            let mut state = Attempts::default();
            for status in sequence {
                state.record(status)?;
            }
            assert_eq!(state.first.as_deref(), Some(first));
            assert!(state.saved);
            assert_eq!(state.count, 2);
            assert!(state.record("started").is_err());
        }
        Ok(())
    }
}
