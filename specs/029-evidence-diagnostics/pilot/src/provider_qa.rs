#![forbid(unsafe_code)]
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Debug)]
struct Row {
    paper: String,
    label: &'static str,
    state: String,
    a: f64,
    e: f64,
    window: usize,
    cite: usize,
}
type Rows = BTreeMap<String, Row>;
fn field<'a>(s: &'a str, k: &str) -> R<&'a str> {
    Ok(s.split_ascii_whitespace()
        .find_map(|f| f.strip_prefix(k))
        .ok_or_else(|| format!("missing {k}"))?)
}
fn main() -> R<()> {
    let dir = std::env::args().nth(1).ok_or("dir")?;
    let corpus: BTreeMap<String, Value> =
        serde_json::from_slice(&fs::read("data/benchmarks/qasper/qasper-dev-v0.3.json")?)?;
    let mut ids = BTreeMap::new();
    for (p, v) in corpus.iter().take(5) {
        for (i, q) in v["qas"].as_array().ok_or("qas")?.iter().enumerate() {
            let labels = q["answers"]
                .as_array()
                .ok_or("answers")?
                .iter()
                .map(|v| v["answer"]["unanswerable"].as_bool().ok_or("label"))
                .collect::<Result<BTreeSet<_>, _>>()?;
            let label = if labels.len() > 1 {
                "mixed"
            } else if labels.contains(&true) {
                "negative"
            } else {
                "positive"
            };
            ids.insert(q["question_id"].as_str().ok_or("id")?, (p, i, label));
        }
    }
    if ids.len() != 20 {
        return Err("count".into());
    }
    let mut out = fs::File::create(format!("{dir}/summary.csv"))?;
    let mut cases = fs::File::create(format!("{dir}/per-question.csv"))?;
    let mut paired = fs::File::create(format!("{dir}/paired.csv"))?;
    writeln!(
        out,
        "model,answer_f1,evidence_f1,answered,abstained,missing,positive_ans_f1,positive_evid_f1,positive_refused,negative_answered,window_hit,cite_hit,answered_no_ref,turn_p50_ms,turn_p95_ms,input_tokens_saved,output_tokens_saved"
    )?;
    writeln!(
        cases,
        "model,paper,idx,question_id,type,status,answer_f1,evidence_f1,window_gold,cited_gold"
    )?;
    writeln!(
        paired,
        "model,control,n,answer_delta,evidence_delta,wins,ties,losses,leave_one_paper_out_answer_min,answer_max,evidence_min,evidence_max"
    )?;
    let mut arms = BTreeMap::new();
    for arm in [
        "keyword", "single", "cor", "rrf", "cfr", "cf", "co", "gg", "full",
    ] {
        let name = if matches!(arm, "keyword" | "full") {
            arm.to_owned()
        } else {
            format!("pilot-{arm}")
        };
        let path = format!("{dir}/{name}.score.txt");
        if !fs::exists(&path)? {
            continue;
        }
        let text = fs::read_to_string(path)?;
        let Some(end) = text.lines().find(|l| l.starts_with("n=20 ")) else {
            continue;
        };
        let turn = text
            .lines()
            .find(|l| l.starts_with("stage=turn "))
            .ok_or("turn")?;
        let mut input = 0usize;
        let mut output = 0usize;
        let mut hits = BTreeMap::new();
        let mut rows = Rows::new();
        for line in text.lines() {
            if line.starts_with("stage=quick_") {
                input += field(line, "reported_input=")?.parse::<usize>()?;
                output += field(line, "reported_output=")?.parse::<usize>()?;
            }
            if line.starts_with("replay ") {
                let id = line.split_ascii_whitespace().nth(1).ok_or("id")?;
                let w = field(line, "window(")?
                    .split('/')
                    .next()
                    .ok_or("window")?
                    .parse::<usize>()?;
                hits.insert(id, (w, field(line, "cited_hits=")?.parse::<usize>()?));
            }
            let parts = line.split_ascii_whitespace().collect::<Vec<_>>();
            if let [id, raw, a, e] = parts.as_slice()
                && let Some(&(p, i, label)) = ids.get(id)
            {
                let state = raw.trim_matches('"');
                let (w, c) = if state == "missing" {
                    (0, 0)
                } else {
                    *hits.get(id).ok_or("no replay")?
                };
                writeln!(cases, "{arm},{p},{i},{id},{label},{state},{a},{e},{w},{c}")?;
                rows.insert(
                    id.to_string(),
                    Row {
                        paper: p.to_string(),
                        label,
                        state: state.into(),
                        a: a.parse()?,
                        e: e.parse()?,
                        window: w,
                        cite: c,
                    },
                );
            }
        }
        if rows.len() != 20 {
            return Err("incomplete".into());
        }
        let pos = rows
            .values()
            .filter(|v| v.label == "positive")
            .collect::<Vec<_>>();
        if pos.len() != 17 {
            return Err("number of positive".into());
        }
        let pa = pos.iter().map(|v| v.a).sum::<f64>() * 100. / 17.;
        let pe = pos.iter().map(|v| v.e).sum::<f64>() * 100. / 17.;
        let window = rows.values().filter(|v| v.window > 0).count();
        let cite = rows.values().filter(|v| v.cite > 0).count();
        let nocite = rows
            .values()
            .filter(|v| v.label != "negative" && v.state == "answered" && v.cite == 0)
            .count();
        writeln!(
            out,
            "{arm},{},{},{},{},{},{pa:.3},{pe:.3},{},{},{window},{cite},{nocite},{},{},{input},{output}",
            field(end, "answer_f1=")?,
            field(end, "evidence_f1=")?,
            field(end, "answered=")?,
            field(end, "abstained=")?,
            field(end, "errors=")?,
            pos.iter().filter(|v| v.state == "not_found").count(),
            rows.values()
                .filter(|v| v.label == "negative" && v.state == "answered")
                .count(),
            field(turn, "p50_ms=")?,
            field(turn, "p95_ms=")?
        )?;
        arms.insert(arm, rows);
    }
    for (arm, rows) in &arms {
        for (control, base) in &arms {
            if control == arm {
                continue;
            }
            let mut pairs = Vec::new();
            for (id, v) in rows {
                let b = base.get(id).ok_or("id")?;
                if b.state != "missing" && v.state != "missing" {
                    pairs.push((&v.paper, v.a - b.a, v.e - b.e));
                }
            }
            let n = pairs.len();
            let wins = pairs.iter().filter(|p| p.1 > 1e-8).count();
            let losses = pairs.iter().filter(|p| p.1 < -1e-8).count();
            let delta = |skip: &str| {
                let mut a = 0.;
                let mut e = 0.;
                let mut count = 0.;
                for (p, x, y) in &pairs {
                    if p.as_str() != skip {
                        a += x;
                        e += y;
                        count += 1.;
                    }
                }
                (100. * a / count, 100. * e / count)
            };
            let (a, e) = delta("");
            let mut aa = Vec::new();
            let mut ee = Vec::new();
            for p in corpus.keys().take(5) {
                let (x, y) = delta(p);
                aa.push(x);
                ee.push(y);
            }
            aa.sort_by(f64::total_cmp);
            ee.sort_by(f64::total_cmp);
            writeln!(
                paired,
                "{arm},{control},{n},{a:.3},{e:.3},{wins},{},{losses},{:.3},{:.3},{:.3},{:.3}",
                n - wins - losses,
                aa.first().ok_or("empty")?,
                aa.last().ok_or("empty")?,
                ee.first().ok_or("empty")?,
                ee.last().ok_or("empty")?
            )?;
        }
    }
    Ok(())
}
