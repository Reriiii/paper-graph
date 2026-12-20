#![forbid(unsafe_code)]
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
fn main() -> R<()> {
    let dir = std::env::args().nth(1).ok_or("dir")?;
    let mut lookup = BTreeMap::new();
    let mut ids = BTreeMap::new();
    let papers = [
        "1503.00841",
        "1601.02403",
        "1603.01514",
        "1603.01987",
        "1603.08594",
    ];
    let metrics = fs::read_to_string("data/benchmarks/029-eval/providers-5dev/metrics.csv")?;
    for line in metrics.lines() {
        let parts = line.split(',').collect::<Vec<_>>();
        if let ["metric", paper, q, arm, _, _, _, h5, _, _] = parts.as_slice() {
            lookup.insert((*paper, *q, *arm), h5.parse::<usize>()?);
        }
    }
    let cases = fs::read_to_string(format!("{dir}/per-question.csv"))?;
    let mut saved = 0;
    let mut check = 0;
    for line in cases.lines().skip(1) {
        let parts = line.split(',').collect::<Vec<_>>();
        let [arm, paper, q, id, label, state, _, _, w, _] = parts.as_slice() else {
            return Err("case".into());
        };
        if matches!(*arm, "keyword" | "full") {
            continue;
        }
        let p = papers.iter().position(|p| p == paper).ok_or("paper")?;
        if *state == "missing" {
            continue;
        }
        if *label != "negative" {
            let n = lookup
                .get(&(format!("p{p}").as_str(), *q, *arm))
                .copied()
                .ok_or("unknown")?;
            if n != w.parse::<usize>()? {
                return Err(format!("reference mismatch {arm} {id}").into());
            }
            check += 1;
        }
        ids.insert(*id, (p, q.parse::<usize>()?));
        saved += 1;
    }
    let mut groups = BTreeMap::new();
    let mut count = 0;
    for arm in ["cf", "gg", "co", "single", "cfr", "cor", "rrf"] {
        let path = format!("{dir}/dev/route-reader-pilot-{arm}-0-5.jsonl");
        if !fs::exists(format!("{dir}/pilot-{arm}.score.txt"))? {
            continue;
        }
        let log = fs::read_to_string(format!("data/benchmarks/029-eval/qa-5dev/pilot-{arm}.log"))?;
        let mut choices = BTreeMap::new();
        for line in log.lines().filter(|l| l.starts_with("cache ")) {
            let (key, rest) = line.split_once(" [").ok_or("cache")?;
            let mut iter = key.split_whitespace().skip(1);
            let p = iter.next().ok_or("p")?.parse::<usize>()?;
            let q = iter.next().ok_or("q")?.parse::<usize>()?;
            let ranks: BTreeSet<usize> = serde_json::from_str(&format!("[{rest}"))?;
            if ranks.len() != 5 {
                return Err("rank".into());
            }
            choices.insert((p, q), ranks);
        }
        if choices.len() != 20 {
            return Err("incomplete cache selection".into());
        }
        for line in fs::read_to_string(path)?.lines() {
            let v: Value = serde_json::from_str(line)?;
            let id = v["question_id"].as_str().ok_or("id")?;
            let idx = ids.get(id).ok_or("id mismatch")?;
            let refs = choices.get(idx).ok_or("no ranking")?;
            let t = &v["trace"];
            let paragraphs = t["paragraphs"].as_array().ok_or("paragraphs")?;
            let mut seen = BTreeSet::new();
            let docs = paragraphs
                .iter()
                .filter(|p| seen.insert(p[2].as_str()))
                .collect::<Vec<_>>();
            let window = t["decisions"]
                .as_array()
                .ok_or("events")?
                .iter()
                .find(|d| d["stage"] == "window")
                .ok_or("no window")?;
            let rows = window["rows"].as_array().ok_or("rows")?;
            let mut delivered = BTreeSet::new();
            for row in rows {
                let start = row["start"].as_i64().ok_or("start")?;
                let end = row["end"].as_i64().ok_or("end")?;
                let i = docs
                    .iter()
                    .position(|p| {
                        p[0].as_i64().is_some_and(|x| x <= start)
                            && p[1].as_i64().is_some_and(|x| x >= end)
                    })
                    .ok_or("outside paragraph")?;
                delivered.insert(i);
            }
            if &delivered != refs {
                return Err(format!("mismatch {arm} {id}").into());
            }
            let text = v["predicted_answer"].as_str().ok_or("answer")?.to_owned();
            let state = v["outcome"].as_str().ok_or("state")?.to_owned();
            groups
                .entry((id.to_owned(), serde_json::to_string(rows)?))
                .or_insert_with(Vec::new)
                .push((arm, state, text));
            count += 1;
        }
    }
    if count != saved {
        return Err("count mismatch".into());
    }
    let mut out = fs::File::create(format!("{dir}/same-window.csv"))?;
    writeln!(
        out,
        "question_id,arms,n_distinct_outcomes,n_distinct_answers"
    )?;
    let mut repeated = 0;
    let mut changed = 0;
    let mut changed_state = 0;
    for ((id, _), trials) in groups {
        if trials.len() < 2 {
            continue;
        }
        let arms = trials.iter().map(|v| v.0).collect::<Vec<_>>().join("+");
        let states = trials.iter().map(|v| &v.1).collect::<BTreeSet<_>>().len();
        let answers = trials.iter().map(|v| &v.2).collect::<BTreeSet<_>>().len();
        writeln!(out, "{id},{arms},{states},{answers}")?;
        repeated += 1;
        changed += usize::from(answers > 1);
        changed_state += usize::from(states > 1);
    }
    println!(
        "verified delivery={count} verified hits={check} repeated_groups={repeated} distinct_answers={changed} distinct_outcomes={changed_state}"
    );
    Ok(())
}
