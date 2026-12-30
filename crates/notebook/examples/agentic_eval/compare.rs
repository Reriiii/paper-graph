//! Offline comparison. Use the same trimmed prediction boundaries on both revisions.
use super::{DEV, RunError, audit, metrics};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

struct Run {
    manifest: Value,
    rows: BTreeMap<String, Value>,
}

fn read(dir: &Path, name: &str) -> Result<String, RunError> {
    use std::io::Read;
    let path = dir.join(name);
    if !fs::symlink_metadata(&path)?.is_file() {
        return Err("expected regular run file".into());
    }
    let mut s = String::new();
    const MAX: u64 = 32 * 1024 * 1024;
    fs::File::open(path)?.take(MAX + 1).read_to_string(&mut s)?;
    if s.len() as u64 > MAX {
        return Err("run file too large".into());
    }
    Ok(s)
}

impl Run {
    fn open(path: &Path) -> Result<Self, RunError> {
        let manifest = serde_json::from_str(&read(path, "run.json")?)?;
        Self::parse(manifest, &read(path, "results.jsonl")?)
    }

    fn parse(manifest: Value, log: &str) -> Result<Self, RunError> {
        let plan = manifest["questions"]
            .as_array()
            .ok_or("missing question plan")?;
        if manifest["run"]["dataset"] != DEV
            || manifest["run"]["split"] != "dev"
            || manifest["run"]["arm"] != "chat"
            || !(1..=super::chat_limit(manifest["free_nvidia"] == true)).contains(&plan.len())
            || manifest["limit"] != plan.len()
            || !manifest["timeout_s"].is_u64()
        {
            return Err("expected a bounded QASPER dev chat run".into());
        }
        let mut rows = BTreeMap::new();
        for line in log.lines() {
            let row: Value = serde_json::from_str(line)?;
            let id = row["question_id"].as_str().ok_or("missing ID")?;
            if !row["elapsed_ms"].is_u64()
                || !row["question"].is_string()
                || !row["paper"].is_string()
                || !row["gold"].as_array().is_some_and(|g| !g.is_empty())
                || !matches!(
                    row["outcome"].as_str(),
                    Some(
                        "answered"
                            | "not_found"
                            | "timeout"
                            | "index_timeout"
                            | "index_error"
                            | "error"
                    )
                )
            {
                return Err("invalid result".into());
            }
            if rows.insert(id.to_owned(), row).is_some() || rows.len() > plan.len() {
                return Err("duplicate or extra result".into());
            }
        }
        if rows.len() != plan.len()
            || !rows.iter().all(|(id, row)| {
                plan.iter()
                    .any(|p| p["question_id"] == *id && p["paper"] == row["paper"])
            })
        {
            return Err("results do not match manifest".into());
        }
        Ok(Self { manifest, rows })
    }
}

fn scores(row: &Value) -> Result<Option<[f64; 3]>, RunError> {
    if !matches!(row["outcome"].as_str(), Some("answered" | "not_found")) {
        return Ok(None);
    }
    let gold = row["gold"].as_array().ok_or("missing gold")?;
    let answer = row["predicted_answer"].as_str().ok_or("missing answer")?;
    let raw: Vec<String> = serde_json::from_value(
        row.get("raw_predicted_evidence")
            .unwrap_or(&row["predicted_evidence"])
            .clone(),
    )?;
    let mut pred = json!({"predicted_answer":answer,"predicted_evidence":raw});
    let [a, e] = metrics::score(&pred, gold);
    if row["mapping_error"] == true {
        return Ok(Some([100. * a, 0., 0.]));
    }
    pred["predicted_evidence"] = json!(audit::trimmed(&raw));
    Ok(Some([
        a * 100.,
        metrics::score(&pred, gold)[1] * 100.,
        e * 100.,
    ]))
}

#[derive(Default)]
struct Totals {
    n: usize,
    sum: [[f64; 4]; 2],
}

impl Totals {
    fn record(&mut self, values: [[f64; 4]; 2]) {
        self.n += 1;
        for (s, v) in self.sum.iter_mut().zip(values) {
            for (total, x) in s.iter_mut().zip(v) {
                *total += x
            }
        }
    }
    fn summary(&self) -> Value {
        let metric = |i: usize| {
            if self.n == 0 {
                return Value::Null;
            }
            let [a, b] = self.sum.map(|s| s[i] / self.n as f64);
            json!({"control":a,"candidate":b,"delta":b-a})
        };
        json!({"n":self.n,"answer_f1":metric(0),"evidence_f1":metric(1),"raw_evidence_f1":metric(2),"mean_ms":metric(3)})
    }
}

fn report(a: &Run, b: &Run) -> Result<Value, RunError> {
    if a.rows.keys().ne(b.rows.keys()) || a.manifest["timeout_s"] != b.manifest["timeout_s"] {
        return Err("different question IDs or deadlines".into());
    }
    if (a.manifest["free_nvidia"] == true) != (b.manifest["free_nvidia"] == true) {
        return Err("different retrieval providers".into());
    }
    let mut full = Totals::default();
    let mut paired = Totals::default();
    let mut changes = Vec::new();
    let mut outcomes: [BTreeMap<String, usize>; 2] = Default::default();
    for (id, left) in &a.rows {
        let right = b.rows.get(id).ok_or("missing question")?;
        if ["keyword_only", "local_sparse", "local_rerank"]
            .iter()
            .any(|key| (left[*key] == true) != (right[*key] == true))
        {
            return Err("different retrieval modes for the same question".into());
        }
        if ["question", "paper", "gold"]
            .iter()
            .any(|k| left[*k] != right[*k])
        {
            return Err("question, reference or paper mismatch".into());
        }
        let mut common = true;
        let mut values = [[0.; 4]; 2];
        for (i, row) in [left, right].iter().enumerate() {
            *outcomes[i]
                .entry(row["outcome"].as_str().ok_or("missing outcome")?.to_owned())
                .or_default() += 1;
            let score = scores(row)?;
            common &= score.is_some();
            values[i][..3].copy_from_slice(&score.unwrap_or_default());
            values[i][3] = row["elapsed_ms"].as_u64().ok_or("missing latency")? as f64;
        }
        full.record(values);
        if common {
            paired.record(values)
        }
        changes.push(
            json!({"question_id":id,"control":left["outcome"],"candidate":right["outcome"],
            "answer_delta":values[1][0]-values[0][0],"evidence_delta":values[1][1]-values[0][1],
            "elapsed_ms_delta":values[1][3]-values[0][3]}),
        );
    }
    let config = |r: &Run, i: usize| {
        json!({"executable":r.manifest["run"]["executable"],
        "visuals":r.manifest["visuals"].as_bool().unwrap_or(false),"outcomes":outcomes[i]})
    };
    Ok(
        json!({"control":config(a,0),"candidate":config(b,1),"full_slice":full.summary(),
        "completed_pairs":paired.summary(),"questions":changes}),
    )
}

pub(crate) fn run(args: impl Iterator<Item = String>) -> Result<(), RunError> {
    let dirs: Vec<_> = args.collect();
    let [left, right] = dirs.as_slice() else {
        return Err("expected --compare CONTROL_DIR CANDIDATE_DIR".into());
    };
    let results = report(&Run::open(Path::new(left))?, &Run::open(Path::new(right))?)?;
    println!("{}", serde_json::to_string_pretty(&results)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_legacy_and_new_by_identity_and_keep_timeouts() -> Result<(), RunError> {
        let cfg = json!({"run":{"dataset":DEV,"split":"dev","arm":"chat"},"limit":2,"timeout_s":180,
            "questions":[{"paper":"p","question_id":"1"},{"paper":"p","question_id":"2"}]});
        let mut first = json!({"question_id":"1","paper":"p","question":"Who?","elapsed_ms":20,
            "gold":[{"answer":{"free_form_answer":"Cedar","evidence":["Cedar won."]}}],
            "outcome":"answered","predicted_answer":"Cedar","predicted_evidence":[" Cedar won. "]});
        let mut second = first.clone();
        second["question_id"] = json!("2");
        let parse = |a: &Value, b: &Value| Run::parse(cfg.clone(), &format!("{a}\n{b}"));
        assert!(parse(&first, &first).is_err());
        let old = parse(&first, &second)?;
        first["predicted_evidence"] = json!(["Cedar won."]);
        second["outcome"] = json!("timeout");
        let mut new = parse(&second, &first)?;
        let r = report(&old, &new)?;
        assert_eq!(r["completed_pairs"]["n"], 1);
        assert_eq!(r["completed_pairs"]["evidence_f1"]["delta"], 0.);
        assert_eq!(r["full_slice"]["raw_evidence_f1"]["control"], 0.);
        assert_eq!(r["full_slice"]["answer_f1"]["delta"], -50.);
        assert_eq!(r["full_slice"]["evidence_f1"]["delta"], -50.);
        first["keyword_only"] = json!(true);
        assert!(report(&old, &parse(&second, &first)?).is_err());
        first["keyword_only"] = json!(false);
        first["local_sparse"] = json!(true);
        assert!(report(&old, &parse(&second, &first)?).is_err());
        first["local_sparse"] = json!(false);
        new.manifest["free_nvidia"] = json!(true);
        assert!(report(&old, &new).is_err());
        second["question"] = json!("Other?");
        assert!(report(&old, &parse(&second, &first)?).is_err());
        second["question_id"] = json!("3");
        assert!(parse(&first, &second).is_err());
        Ok(())
    }
}
