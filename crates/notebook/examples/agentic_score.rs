//! Score a complete or interrupted QASPER diagnostic. Missing rows score zero.
//! Usage: agentic_score OFFSET PAPER_COUNT [--split dev|train|test] [--spans] [--timings] [--quotes] [--selected] [--replay] [--against CONTROL.jsonl] PREDICTIONS.jsonl [MORE_SHARDS...]
#[path = "agentic_score/attempts.rs"]
mod attempts;
#[path = "agentic_eval/identity.rs"]
mod identity;
#[path = "agentic_score/paired.rs"]
mod paired;
#[path = "agentic_eval/projection.rs"]
mod projection;
#[path = "agentic_score/replay.rs"]
mod replay;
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

#[derive(Default)]
struct Times {
    degraded: usize,
    input: u64,
    output: u64,
    limited: usize,
    elapsed: Vec<u64>,
    retries: u64,
    backoff: u64,
    cache_hits: usize,
}

impl Times {
    fn record(&mut self, event: &Value) {
        if let Some(ms) = event["elapsed_ms"].as_u64() {
            self.elapsed.push(ms);
            self.retries += event["retries"].as_u64().unwrap_or_default();
            self.backoff += event["backoff_ms"].as_u64().unwrap_or_default();
            self.cache_hits += usize::from(event["status"] == "cache_hit");
            self.degraded += usize::from(event["status"] == "degraded");
            self.input += event["input_tokens"].as_u64().unwrap_or_default();
            self.output += event["output_tokens"].as_u64().unwrap_or_default();
            self.limited += event["http_statuses"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| **s == 429)
                .count();
        }
    }

    fn percentiles(&mut self) -> Option<(u64, u64, u64)> {
        self.elapsed.sort_unstable();
        let n = self.elapsed.len();
        let max = *self.elapsed.last()?;
        let median = self.elapsed[(n - 1) / 2].midpoint(self.elapsed[n / 2]);
        Some((median, self.elapsed[(95 * n).div_ceil(100) - 1], max))
    }
}

// A question can have several reviews. Count model calls separately from
// transport retries, retrieval and local actions.
#[derive(Default)]
struct ReviewStats {
    routes: BTreeMap<&'static str, usize>,
    generation_calls: usize,
    review_calls: usize,
    worker_calls: usize,
    router_calls: usize,
}

impl ReviewStats {
    fn record(&mut self, trace: &Value) {
        for event in trace["decisions"].as_array().into_iter().flatten() {
            if event["stage"] == "decision_review" {
                let route = match event["route"].as_str() {
                    Some("approve") => "approve",
                    Some("deep_review") => "deep_review",
                    Some("investigate") => "investigate",
                    Some("provider_fallback") => "provider_fallback",
                    _ => "unknown",
                };
                *self.routes.entry(route).or_default() += 1;
            }
        }
        for event in trace["timing"]["samples"].as_array().into_iter().flatten() {
            match event["stage"].as_str() {
                Some("lightning_lookup") => self.worker_calls += 1,
                Some("route_choice") => self.router_calls += 1,
                Some("quick_support" | "review" | "support" | "blind_read") => {
                    self.review_calls += 1;
                    self.generation_calls += 1;
                }
                Some("quick_synthesis" | "decision" | "synthesis" | "recovery") => {
                    self.generation_calls += 1;
                }
                _ => {}
            }
        }
    }
}

// Summarize recorded completions only. Nested stages overlap, so never
// add retrieval to query/rerank or investigation to generation.
fn timings(predictions: &Rows) {
    let mut times = BTreeMap::<&str, Times>::new();
    let mut reviews = ReviewStats::default();
    for prediction in predictions.values() {
        let trace = &prediction["trace"];
        reviews.record(trace);
        times.entry("turn").or_default().record(trace);
        if let Some(ms) = trace["first_visible_ms"].as_u64() {
            times.entry("first_visible").or_default().elapsed.push(ms);
        }
        if let Some(samples) = trace["timing"]["samples"].as_array() {
            for sample in samples {
                if let Some(stage) = sample["stage"].as_str() {
                    times.entry(stage).or_default().record(sample);
                }
            }
        }
    }
    if reviews.generation_calls > 0 || !reviews.routes.is_empty() {
        println!(
            "saved_text_generation_calls={} of_which_reviews={} worker_calls={} router_calls={} decision_routes={:?}",
            reviews.generation_calls + reviews.worker_calls,
            reviews.review_calls,
            reviews.worker_calls,
            reviews.router_calls,
            reviews.routes
        );
    }
    for (stage, mut t) in times {
        if let Some((p50, p95, max)) = t.percentiles() {
            println!(
                "stage={stage} n={} p50_ms={p50} p95_ms={p95} max_ms={max} retries={} backoff_ms={} cache_hits={} degraded={} http_429={} reported_input={} reported_output={}",
                t.elapsed.len(),
                t.retries,
                t.backoff,
                t.cache_hits,
                t.degraded,
                t.limited,
                t.input,
                t.output
            );
        }
    }
}

// Audit attribution separately from historical F1. Map to source paragraphs
// before consulting references. Partial and ambiguous matches stay unresolved.
fn quote_audit(doc: &Value, p: &Value, gold: &[Value]) -> Option<(usize, usize, usize)> {
    let citations = p["trace"]["citations"].as_array()?;
    let predicted = p["predicted_evidence"].as_array()?;
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let paragraphs: Vec<_> = doc["abstract"]
        .as_str()
        .into_iter()
        .chain(
            doc["full_text"]
                .as_array()?
                .iter()
                .filter_map(|section| section["paragraphs"].as_array())
                .flatten()
                .filter_map(Value::as_str),
        )
        .map(|s| (s, normalize(s)))
        .collect();
    let mut mapped = 0;
    let mut missed = 0;
    for citation in citations {
        let Some(text) = citation["quote"].as_str() else {
            continue;
        };
        let quote = normalize(text);
        if quote.is_empty() {
            continue;
        }
        let mut candidates = paragraphs.iter().filter(|(_, body)| body.contains(&quote));
        let Some((source, _)) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() {
            continue;
        }
        mapped += 1;
        let referenced = gold
            .iter()
            .map(|v| &v["answer"])
            .filter(|a| a["unanswerable"] == false)
            .filter_map(|a| a["evidence"].as_array())
            .flatten()
            .any(|s| s.as_str() == Some(*source));
        if referenced && !predicted.iter().any(|s| s.as_str() == Some(*source)) {
            missed += 1;
        }
    }
    Some((citations.len(), mapped, missed))
}

fn check_run(predictions: &Rows, corpus: &std::path::Path) -> Result<(), Err> {
    let mut traces = predictions.values().map(|row| &row["trace"]);
    let first = traces.next().ok_or("no predictions")?;
    if traces.any(|trace| trace["arm"] != first["arm"] || trace["run"] != first["run"]) {
        return Err("mixed routing arms, builds or datasets".into());
    }
    let run = &first["run"];
    if !run.is_null()
        && (run["arm"] != first["arm"]
            || run["dataset"] != identity::fingerprint(corpus)?
            || run["executable"].as_str().is_none_or(str::is_empty))
    {
        return Err("run does not match the corpus or arm".into());
    }
    Ok(())
}

fn prepare(rows: &mut Rows, split: &str, spans: bool) -> Result<(), Err> {
    check_run(rows, &identity::corpus(split))?;
    for (id, row) in rows {
        let run = &row["trace"]["run"];
        if run["split"].as_str().unwrap_or("test") != split {
            return Err("prediction split mismatch".into());
        }
        if spans {
            let mapped = projection::project(
                &row["trace"],
                row["outcome"].as_str().ok_or("invalid outcome")?,
            )
            .map_err(|e| format!("{id}: {e}"))?;
            row["predicted_evidence"] = serde_json::json!(mapped);
        }
    }
    Ok(())
}

fn main() -> Result<(), Err> {
    let mut args = std::env::args().skip(1).peekable();
    let offset: usize = args.next().ok_or("missing offset")?.parse()?;
    let count: usize = args.next().ok_or("missing count")?.parse()?;
    let split = identity::split(&mut args)?.unwrap_or("test");
    let spans = args.next_if(|s| s == "--spans").is_some();
    let corpus = identity::corpus(split);
    println!(
        "split={split} projection={}",
        if spans { "spans" } else { "as_exported" }
    );
    let docs: Rows = serde_json::from_slice(&fs::read(corpus)?)?;
    if count == 0 || offset.saturating_add(count) > docs.len() {
        return Err("invalid paper range".into());
    }
    if args.next_if(|s| s == "--attempts").is_some() {
        let path = args.next().ok_or("missing attempt history")?;
        if spans || args.next().is_some() {
            return Err("expected one attempt history only".into());
        }
        return attempts::report(&docs, offset, count, split, &path);
    }
    let show_times = args.next_if(|s| s == "--timings").is_some();
    let audit = args.next_if(|s| s == "--quotes").is_some();
    let selected = args.next_if(|s| s == "--selected").is_some();
    let show_replay = args.next_if(|s| s == "--replay").is_some();
    let mut pairs = paired::Pairs::default();
    let mut control = if args.next_if(|s| s == "--against").is_some() {
        if selected {
            return Err("paired scoring requires the full paper range".into());
        }
        let mut base = rows(&args.next().ok_or("missing control path")?)?;
        prepare(&mut base, split, spans)?;
        Some(base)
    } else {
        None
    };
    let mut coverage = replay::Coverage::default();
    let mut predictions = Rows::new();
    for path in args {
        for (id, p) in rows(&path)? {
            if predictions.insert(id, p).is_some() {
                return Err("overlapping shards".into());
            }
        }
    }
    prepare(&mut predictions, split, spans)?;
    if let Some(base) = &control {
        let left = &base.values().next().ok_or("missing control")?["trace"]["run"];
        let right = &predictions.values().next().ok_or("missing candidate")?["trace"]["run"];
        if [left, right].iter().any(|r| {
            r["arm"]
                .as_str()
                .is_some_and(|s| s.starts_with("route-reader-"))
        }) && left["executable"] != right["executable"]
        {
            return Err("reader comparison requires the same executable".into());
        }
    }
    if show_times {
        timings(&predictions);
    }
    let mut total = 0u32;
    let mut refused = 0;
    let mut answered = 0;
    let mut missing = 0;
    let mut positive = 0;
    let mut declined = 0;
    let mut partial = 0;
    let mut negative = 0;
    let mut answered_negative = 0;
    let mut reasons = BTreeMap::<String, usize>::new();
    let mut answer = 0.;
    let mut evidence = 0.;
    for doc in docs.values().skip(offset).take(count) {
        for q in doc["qas"].as_array().ok_or("missing questions")? {
            let id = q["question_id"].as_str().ok_or("missing question ID")?;
            if selected && !predictions.contains_key(id) {
                continue;
            }
            let gold = q["answers"]
                .as_array()
                .filter(|a| !a.is_empty())
                .ok_or("missing answers")?;
            let answerable = gold.iter().all(|v| v["answer"]["unanswerable"] == false);
            let unanswerable = gold.iter().all(|v| v["answer"]["unanswerable"] == true);
            total += 1;
            if let Some(base) = &mut control {
                pairs.compare(q, gold, base, predictions.get(id))?;
            }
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
                Some("answered") => {
                    answered += 1;
                    partial += usize::from(p["trace"]["partial"] == true);
                    answered_negative += usize::from(unanswerable);
                }
                Some("not_found") => {
                    refused += 1;
                    declined += i32::from(answerable);
                    let reason = p["trace"]["timing"]["samples"]
                        .as_array()
                        .and_then(|events| {
                            events
                                .iter()
                                .rev()
                                .find(|e| e["stage"] == "insufficient_evidence")
                        })
                        .and_then(|e| e["status"].as_str())
                        .unwrap_or("unspecified");
                    *reasons.entry(reason.to_owned()).or_default() += 1;
                }
                _ => return Err("invalid outcome".into()),
            }
            negative += usize::from(unanswerable);
            if audit && p["outcome"] == "answered" {
                if let Some((quotes, mapped, missed)) = quote_audit(doc, &p, gold) {
                    println!(
                        "quotes id={id} total={quotes} mapped={mapped} missed_reference={missed}"
                    );
                } else {
                    println!("quotes id={id} unavailable");
                }
            }
            let [a, b] = score(&p, gold);
            if show_replay {
                coverage.inspect(id, &p, gold)?;
            }
            answer += a;
            evidence += b;
            println!("{id} {} {a:.6} {b:.6}", p["outcome"]);
        }
    }
    if !predictions.is_empty() || total == 0 {
        return Err("wrong evaluation slice".into());
    }
    if let Some(base) = control {
        if !base.is_empty() {
            return Err("wrong control slice".into());
        }
        pairs.report()?;
    }
    if show_replay {
        coverage.report();
    }
    println!(
        "selected_only={selected} partial={partial} answered_on_unanswerable={answered_negative}/{negative} stop_reasons={reasons:?}"
    );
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
    fn disjoint_shards_still_need_a_common_policy_and_corpus() -> Result<(), Err> {
        let path = std::path::Path::new("Cargo.toml");
        let row = json!({"trace":{"arm":"a","run":{"arm":"a","dataset":identity::fingerprint(path)?,"executable":"first"}}});
        let mut rows = Rows::from([("1".into(), row.clone()), ("2".into(), row)]);
        check_run(&rows, path)?;
        let second = rows.get_mut("2").ok_or("missing fixture")?;
        second["trace"]["run"]["executable"] = json!("second");
        assert!(check_run(&rows, path).is_err());
        rows.remove("2");
        assert!(check_run(&rows, std::path::Path::new("src/lib.rs")).is_err());
        Ok(())
    }
    #[test]
    fn legacy_rows_are_test_only_and_unknown_splits_fail() {
        let mut rows = Rows::from([("a".into(), json!({"trace":{}}))]);
        assert!(prepare(&mut rows, "dev", false).is_err());
        assert!(prepare(&mut rows, "test", false).is_ok());
        let mut args = ["--split".to_owned(), "../test".to_owned()]
            .into_iter()
            .peekable();
        assert!(identity::split(&mut args).is_err());
    }

    #[test]
    fn counts_review_routes_separately_from_generation_and_retries() {
        let mut stats = ReviewStats::default();
        stats.record(&json!({"decisions":[
            {"stage":"decision_review","route":"investigate"},
            {"stage":"decision_review","route":"deep_review"},
            {"verdict":"publish"}],
            "timing":{"samples":[{"stage":"query"},{"stage":"quick_synthesis"},
                {"stage":"decision_review"},{"stage":"decision","retries":3},
                {"stage":"decision_review"},{"stage":"review"},{"stage":"review_decision"}]}}));
        assert_eq!(
            stats.routes,
            BTreeMap::from([("deep_review", 1), ("investigate", 1)])
        );
        assert_eq!((stats.generation_calls, stats.review_calls), (3, 1));
    }
    #[test]
    fn stage_times_ignore_missing_data_and_distinguish_hits_from_retries() {
        let mut t = Times::default();
        t.record(&json!({}));
        assert_eq!(t.percentiles(), None);
        t.record(&json!({"elapsed_ms":0,"status":"cache_hit"}));
        t.record(&json!({"elapsed_ms":10,"retries":1,"backoff_ms":3,"http_statuses":[429,200],"input_tokens":5,"output_tokens":2}));
        assert_eq!((t.limited, t.input, t.output), (1, 5, 2));
        assert_eq!(t.percentiles(), Some((5, 10, 10)));
        assert_eq!((t.cache_hits, t.retries, t.backoff), (1, 1, 3));
        t.elapsed = (1..=20).rev().collect();
        assert_eq!(t.percentiles(), Some((10, 19, 20)));
    }
    #[test]
    fn quote_audit_flags_reference_discarded_by_passage_overlap() {
        let reference = "The counts are split across the two groups in the trial.";
        let doc =
            json!({"abstract":"Unrelated.","full_text":[{"paragraphs":[reference,"Elsewhere."]}]});
        let gold = [json!({"answer":{"unanswerable":false,"evidence":[reference]}})];
        let mut p = json!({"predicted_answer":"two","predicted_evidence":["Elsewhere."],
            "trace":{"citations":[{"quote":"counts are split across\nthe two groups"}]}});
        assert_eq!(score(&p, &gold)[1], 0.);
        assert_eq!(quote_audit(&doc, &p, &gold), Some((1, 1, 1)));
        p["predicted_evidence"] = json!([reference]);
        assert_eq!(quote_audit(&doc, &p, &gold), Some((1, 1, 0)));
        let ambiguous = json!({"abstract":reference,"full_text":[{"paragraphs":[reference]}]});
        assert_eq!(quote_audit(&ambiguous, &p, &gold), Some((1, 0, 0)));
        assert_eq!(quote_audit(&doc, &json!({}), &gold), None);
    }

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
