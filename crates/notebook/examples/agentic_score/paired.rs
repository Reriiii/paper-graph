//! Report paired quality independently from the all-attempt score.
use super::{Err, Rows, Value, score};

#[derive(Default)]
pub(super) struct Pairs {
    n: u32,
    control: [f64; 2],
    candidate: [f64; 2],
    wins: u32,
    losses: u32,
    changed: u32,
}

impl Pairs {
    pub(super) fn compare(
        &mut self,
        question: &Value,
        gold: &[Value],
        control: &mut Rows,
        candidate: Option<&Value>,
    ) -> Result<(), Err> {
        let id = question["question_id"].as_str().ok_or("missing ID")?;
        let Some(base) = control.remove(id) else {
            return Ok(());
        };
        if base["trace"]["question"] != question["question"]
            || !base["predicted_answer"].is_string()
            || !base["predicted_evidence"].is_array()
            || !matches!(base["outcome"].as_str(), Some("answered" | "not_found"))
        {
            return Err("invalid control prediction".into());
        }
        let Some(candidate) = candidate else {
            return Ok(());
        };
        let old = score(&base, gold);
        let new = score(candidate, gold);
        self.n += 1;
        for i in 0..2 {
            self.control[i] += old[i];
            self.candidate[i] += new[i];
        }
        self.wins += u32::from(new[0] > old[0] + 1e-9);
        self.losses += u32::from(new[0] + 1e-9 < old[0]);
        if base["predicted_answer"] != candidate["predicted_answer"] {
            self.changed += 1;
            println!(
                "changed {id} answer_delta={:.6} evidence_delta={:.6}",
                new[0] - old[0],
                new[1] - old[1]
            );
        }
        Ok(())
    }

    pub(super) fn report(&self) -> Result<(), Err> {
        if self.n == 0 {
            return Err("no common predictions".into());
        }
        let scale = 100. / f64::from(self.n);
        println!(
            "paired_n={} changed={} wins={} losses={} control_answer={:.3} candidate_answer={:.3} control_evidence={:.3} candidate_evidence={:.3}",
            self.n,
            self.changed,
            self.wins,
            self.losses,
            self.control[0] * scale,
            self.candidate[0] * scale,
            self.control[1] * scale,
            self.candidate[1] * scale
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_matched_completions_count_as_pairs() -> Result<(), Err> {
        let question = json!({"question_id":"x","question":"Q"});
        let gold = [json!({"answer":{"unanswerable":true}})];
        let mut candidate = json!({"predicted_answer":"No","outcome":"answered","predicted_evidence":[],"trace":{"question":"Q"}});
        let mut control = Rows::from([("x".into(), candidate.clone())]);
        let mut pairs = Pairs::default();
        pairs.compare(&question, &gold, &mut control.clone(), None)?;
        assert!(pairs.report().is_err());
        candidate["predicted_answer"] = json!("Unanswerable");
        candidate["outcome"] = json!("not_found");
        pairs.compare(&question, &gold, &mut control, Some(&candidate))?;
        pairs.compare(&question, &gold, &mut control, Some(&candidate))?;
        assert_eq!((pairs.n, pairs.wins, pairs.changed), (1, 1, 1));
        Ok(())
    }
}
