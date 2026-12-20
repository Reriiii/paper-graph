#![forbid(unsafe_code)]
use serde_json::{Value as V, json};
use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
type R<T> = Result<T, Box<dyn std::error::Error>>;
fn arr(v: &V) -> R<&Vec<V>> {
    v.as_array().ok_or("not array".into())
}
fn s(v: &V) -> R<&str> {
    v.as_str().ok_or("not string".into())
}
fn fetch(tag: &str, mode: &str, data: V) -> R<V> {
    let path = format!("{tag}.json");
    if fs::exists(&path)? {
        return Ok(serde_json::from_slice(&fs::read(path)?)?);
    }
    let start = Instant::now();
    let body = data.to_string();
    let result = if mode.starts_with("cf") {
        let name = if mode == "cf" {
            "@cf/baai/bge-m3"
        } else {
            "@cf/baai/bge-reranker-base"
        };
        // Run the installed CLI with its existing OAuth profile. JSON is data, never a command.
        let escaped = body
            .replace("\\\"", "\\u0022")
            .replace(' ', "\\u0020")
            .replace('"', "\\\"");
        if escaped.encode_utf16().count() > 26800 {
            return Err("CLI batch too long".into());
        }
        let x=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command", "[Console]::OutputEncoding=[Text.Encoding]::UTF8; cf ai run $env:PG_MODEL --body $env:PG_BODY; exit $LASTEXITCODE"]).env("PG_MODEL",name).env("PG_BODY",escaped).env_remove("COHERE_API_KEY").env_remove("GOOGLE_API_KEY").output()?;
        if !x.status.success() {
            return Err(format!("Cloudflare CLI failed {} {tag}", x.status).into());
        }
        serde_json::from_slice::<V>(&x.stdout)?
    } else {
        let (url, k, auth) = match mode {
            "gg" => (
                "https://generativelanguage.googleapis.com/v1beta/models/gemini-embedding-2:batchEmbedContents",
                "GOOGLE_API_KEY",
                "x-goog-api-key: ",
            ),
            "co" => (
                "https://api.cohere.com/v2/embed",
                "COHERE_API_KEY",
                "Authorization: Bearer ",
            ),
            "cor" => (
                "https://api.cohere.com/v2/rerank",
                "COHERE_API_KEY",
                "Authorization: Bearer ",
            ),
            _ => return Err("bad mode".into()),
        };
        let key = env::var(k)?;
        if !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        {
            return Err("key format".into());
        }
        let temp = format!("{tag}.body");
        fs::write(&temp, body.as_bytes())?;
        let mut curl = Command::new("curl.exe")
            .args([
                "-q",
                "--config",
                "-",
                "-s",
                "--max-time",
                "40",
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                &format!("@{temp}"),
                url,
                "-w",
                "\n%{http_code}",
            ])
            .env_remove("GOOGLE_API_KEY")
            .env_remove("COHERE_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        writeln!(
            curl.stdin.take().ok_or("stdin")?,
            "header = \"{auth}{key}\""
        )?;
        let x = curl.wait_with_output()?;
        fs::remove_file(&temp)?;
        if !x.status.success() {
            return Err(format!("transport {tag} {}", x.status).into());
        }
        let text = String::from_utf8(x.stdout)?;
        let (body, http) = text.rsplit_once('\n').ok_or("no status")?;
        if http == "429"
            && mode == "gg"
            && let Ok(v) = serde_json::from_str::<V>(body)
        {
            for entry in v["error"]["details"].as_array().into_iter().flatten() {
                eprintln!(
                    "Google quota={} wait={}",
                    entry["violations"][0]["quotaId"], entry["retryDelay"]
                );
            }
        }
        if http != "200" {
            return Err(format!("{tag} HTTP {http}").into());
        }
        serde_json::from_str(body)?
    };
    eprintln!(
        "{tag} {}ms neurons={}",
        start.elapsed().as_millis(),
        result["meta"]["neurons"]
    );
    fs::write(path, result.to_string())?;
    Ok(result)
}
fn vectors(
    prefix: &str,
    mode: &str,
    docs: &[String],
    title: &str,
    query: bool,
) -> R<Vec<Vec<f64>>> {
    let mut decoded = Vec::new();
    let mut offset = 0;
    while offset < docs.len() {
        let mut n = 0;
        let batch: Vec<_> = docs
            .iter()
            .skip(offset)
            .take(if mode == "cf" { 16 } else { 48 })
            .take_while(|d| {
                n += d.len() + d.matches(' ').count() * 5 + 20;
                n < 19500
            })
            .collect();
        if batch.is_empty() {
            return Err("too long".into());
        }
        let payload = match mode {
            "cf" => json!({"text":batch}),
            "co" => {
                json!({"model":"embed-v5.0-pro","input_type":if query{"search_query"}else{"search_document"},"texts":batch,"embedding_types":["float"],"output_dimension":512})
            }
            "gg" => {
                json!({"requests":batch.iter().map(|t|json!({"model":"models/gemini-embedding-2","content":{"parts":[{"text": if query{format!("task: question answering | query: {t}")}else{format!("title: {title} | text: {t}")}}]},"outputDimensionality":512})).collect::<Vec<_>>()})
            }
            _ => return Err("model".into()),
        };
        let tag = format!("{prefix}-{mode}-{}-{offset}", if query { "q" } else { "d" });
        if mode == "gg" && !fs::exists(format!("{tag}.json"))? {
            std::thread::sleep(Duration::from_secs(3))
        }
        let r = fetch(&tag, mode, payload)?;
        let rows = match mode {
            "cf" => arr(&r["data"])?,
            "co" => arr(&r["embeddings"]["float"])?,
            _ => arr(&r["embeddings"])?,
        };
        if rows.len() != batch.len() {
            return Err(
                format!("batch length mismatch {tag} {} {}", batch.len(), rows.len()).into(),
            );
        }
        for row in rows {
            let mut v: Vec<f64> = serde_json::from_value(if mode == "gg" {
                row["values"].clone()
            } else {
                row.clone()
            })?;
            let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            if norm <= 0.0 || !norm.is_finite() || v.len() != if mode == "cf" { 1024 } else { 512 }
            {
                return Err("invalid vector".into());
            }
            for val in &mut v {
                *val /= norm
            }
            decoded.push(v);
        }
        offset += batch.len();
    }
    Ok(decoded)
}
fn main() -> R<()> {
    let mode = env::args().nth(1).ok_or("mode")?;
    let data: V = serde_json::from_slice(&fs::read(
        "../../data/benchmarks/qasper/qasper-dev-v0.3.json",
    )?)?;
    let mut papers = data
        .as_object()
        .ok_or("articles")?
        .iter()
        .collect::<Vec<_>>();
    papers.sort_by_key(|(key, _)| *key);
    for (i, (id, p)) in papers.into_iter().take(5).enumerate() {
        let mut docs = vec![s(&p["abstract"])?.to_owned()];
        for sec in arr(&p["full_text"])? {
            for d in arr(&sec["paragraphs"])? {
                docs.push(s(d)?.to_owned())
            }
        }
        let mut seen = BTreeSet::new();
        docs.retain(|text| !text.trim().is_empty() && seen.insert(text.clone()));
        let mut queries = Vec::new();
        let mut refs = Vec::new();
        for q in arr(&p["qas"])? {
            let mut gold = BTreeSet::new();
            for a in arr(&q["answers"])? {
                if a["answer"]["unanswerable"] == true {
                    continue;
                }
                for t in arr(&a["answer"]["evidence"])? {
                    if let Some(index) = docs.iter().position(|d| d == t) {
                        gold.insert(index);
                    }
                }
            }
            if gold.is_empty() && mode == "inspect" {
                let anns = arr(&q["answers"])?;
                let refused = anns
                    .iter()
                    .filter(|a| a["answer"]["unanswerable"] == true)
                    .count();
                let visual = anns
                    .iter()
                    .filter(|a| {
                        a["answer"]["evidence"].as_array().is_some_and(|e| {
                            e.iter().any(|p| {
                                p.as_str().is_some_and(|t| t.starts_with("FLOAT SELECTED:"))
                            })
                        })
                    })
                    .count();
                println!(
                    "Excluded {} of {id}, annotations={} visual={visual} unanswerable={refused}",
                    s(&q["question_id"])?,
                    anns.len()
                );
            }
            if mode == "inspect" {
                let flat = s(&q["question"])?.replace(['\n', '\r'], " ");
                let refs_detail = gold
                    .iter()
                    .filter_map(|x| docs.get(*x))
                    .map(|v| v.chars().take(85).collect::<String>())
                    .collect::<Vec<_>>();
                println!("p{i}-{} {flat} {:?}", queries.len(), refs_detail);
            }
            queries.push(s(&q["question"])?.to_owned());
            refs.push(gold);
        }
        println!(
            "paper {i} {id} docs={} max={} questions={} eligible={} refs={}",
            docs.len(),
            docs.iter().map(String::len).max().unwrap_or_default(),
            queries.len(),
            refs.iter().filter(|v| !v.is_empty()).count(),
            refs.iter().map(BTreeSet::len).sum::<usize>()
        );
        let prefix = format!("p{i}");
        if mode == "inspect" {
            continue;
        }
        if ["gg", "cf", "co"].contains(&mode.as_str()) {
            let dv = vectors(&prefix, &mode, &docs, s(&p["title"])?, false)?;
            let qv = vectors(&prefix, &mode, &queries, s(&p["title"])?, true)?;
            let ranks = qv
                .iter()
                .map(|q| {
                    let mut scored = dv
                        .iter()
                        .enumerate()
                        .map(|(i, d)| (i, d.iter().zip(q).map(|(a, b)| a * b).sum::<f64>()))
                        .collect::<Vec<_>>();
                    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
                    scored.into_iter().map(|e| e.0).collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            fs::write(format!("{prefix}-{mode}.rank"), json!(ranks).to_string())?;
        } else {
            compare(&prefix, &mode, &docs, &queries, &refs)?
        }
    }
    Ok(())
}
fn compare(
    prefix: &str,
    mode: &str,
    docs: &[String],
    queries: &[String],
    refs: &[BTreeSet<usize>],
) -> R<()> {
    let mut runs = Vec::new();
    for provider in ["co", "cf", "gg"] {
        let file = format!("{prefix}-{provider}.rank");
        if !fs::exists(&file)? {
            return Err(format!("pending {file}").into());
        }
        let rows: Vec<Vec<usize>> = serde_json::from_slice(&fs::read(file)?)?;
        if rows.len() != queries.len() {
            return Err("missing questions".into());
        }
        runs.push((provider, rows));
    }
    for (i, (query, gold)) in queries.iter().zip(refs).enumerate() {
        let mut rrf = vec![0_f64; docs.len()];
        let mut pairs = vec![vec![0_f64; docs.len()]; 3];
        for (provider, rows) in &runs {
            let ranks = rows.get(i).ok_or("no ranks")?;
            if ranks.len() != docs.len()
                || ranks.iter().collect::<BTreeSet<_>>().len() != docs.len()
            {
                return Err("rank mismatch".into());
            }
            for (j, k) in ranks.iter().enumerate() {
                for (keys, combined) in [["cf", "co"], ["cf", "gg"], ["co", "gg"]]
                    .iter()
                    .zip(&mut pairs)
                {
                    if keys.contains(provider) {
                        *combined.get_mut(*k).ok_or("invalid combination")? += 1. / (61 + j) as f64;
                    }
                }
                *rrf.get_mut(*k).ok_or("unknown paragraph")? += 1. / (61 + j) as f64
            }
            if mode == "report" {
                report(prefix, i, provider, ranks, gold);
            }
        }
        let mut pool = (0..docs.len()).collect::<Vec<_>>();
        pool.sort_by(|&i, &j| rrf[j].total_cmp(&rrf[i]));
        if mode == "report" && !gold.is_empty() {
            let mut union = BTreeSet::new();
            for (_, ranks) in &runs {
                union.extend(
                    ranks
                        .get(i)
                        .ok_or("missing ranks")?
                        .iter()
                        .take(10)
                        .copied(),
                );
            }
            let hits = |k| pool.iter().take(k).filter(|n| gold.contains(n)).count();
            println!(
                "depth,{prefix},{i},{},{},{},{},{},{},{}",
                gold.len(),
                hits(10),
                hits(20),
                hits(30),
                hits(50),
                union.len(),
                gold.intersection(&union).count()
            );
        }
        pool.truncate(10);
        if mode == "report" {
            report(prefix, i, "rrf", &pool, gold);
            for (name, combined) in ["cf_co", "cf_gg", "co_gg"].iter().zip(pairs) {
                let mut idx = (0..docs.len()).collect::<Vec<_>>();
                idx.sort_by(|&a, &b| combined[b].total_cmp(&combined[a]));
                report(prefix, i, name, &idx, gold);
            }
        }
        let passages = pool
            .iter()
            .map(|i| docs.get(*i).ok_or("invalid passage"))
            .collect::<Result<Vec<_>, _>>()?;
        for ranker in ["cor", "cfr", "single"] {
            if mode != "report" && mode != ranker {
                continue;
            }
            let tag = format!("{prefix}-{ranker}-r-{i}");
            let file = format!("{tag}.json");
            let cached = fs::exists(&file)?;
            if !cached && mode == "report" {
                continue;
            }
            let cf_pool = runs
                .iter()
                .find(|(key, _)| *key == "cf")
                .and_then(|(_, v)| v.get(i))
                .and_then(|r| r.get(..10))
                .ok_or("no CF pool")?;
            let pool = if ranker == "single" {
                cf_pool
            } else {
                pool.as_slice()
            };
            let body = if ranker != "cfr" {
                let selected = pool
                    .iter()
                    .map(|k| docs.get(*k).ok_or("missing doc"))
                    .collect::<Result<Vec<_>, _>>()?;
                json!({"model":"rerank-v5.0-pro","query":query,"documents":selected,"top_n":pool.len()})
            } else {
                json!({"query":query,"contexts":passages.iter().map(|s|json!({"text":s})).collect::<Vec<_>>(),"top_k":pool.len()})
            };
            let r = fetch(&tag, if ranker == "single" { "cor" } else { ranker }, body)?;
            let (rows, id, score) = if ranker != "cfr" {
                (arr(&r["results"])?, "index", "relevance_score")
            } else {
                (arr(&r["response"])?, "id", "score")
            };
            let mut sorted = Vec::new();
            for row in rows {
                let idx = usize::try_from(row[id].as_u64().ok_or("invalid id")?)?;
                sorted.push((
                    *pool.get(idx).ok_or("foreign id")?,
                    row[score].as_f64().ok_or("invalid score")?,
                ));
            }
            if sorted.iter().map(|x| x.0).collect::<BTreeSet<_>>().len() != pool.len()
                || sorted.len() != pool.len()
            {
                return Err("incomplete reranking".into());
            }
            sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
            let indices = sorted.iter().map(|t| t.0).collect::<Vec<_>>();
            if mode == "report" {
                report(prefix, i, ranker, &indices, gold);
            }
            if ranker != "cfr" && !cached {
                std::thread::sleep(Duration::from_millis(6050))
            }
        }
    }
    Ok(())
}
fn report(paper: &str, i: usize, mode: &str, rank: &[usize], gold: &BTreeSet<usize>) {
    if gold.is_empty() {
        return;
    }
    let hits = |k| rank.iter().take(k).filter(|i| gold.contains(i)).count();
    let rr = rank
        .iter()
        .take(10)
        .position(|i| gold.contains(i))
        .map_or(0., |n| 1. / (n + 1) as f64);
    println!(
        "metric,{paper},{i},{mode},{},{},{},{},{},{}",
        gold.len(),
        hits(1),
        hits(3),
        hits(5),
        hits(10),
        rr
    );
}
