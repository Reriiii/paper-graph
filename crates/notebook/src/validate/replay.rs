//! Optional offline comparison against saved first-pass prompts, never model calls.
use super::*;
use domain::ids::PaperId;
use search::hybrid::RetrievedPassage;
use serde_json::Value;
use std::{collections::BTreeMap, error::Error, fs, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn rows(path: &Path) -> Result<BTreeMap<String, Value>> {
    let mut rows = BTreeMap::new();
    for line in fs::read_to_string(path)?.lines() {
        let row: Value = serde_json::from_str(line)?;
        let id = row["id"].as_str().ok_or("missing replay ID")?.to_owned();
        if rows.insert(id, row).is_some() {
            return Err("duplicate replay ID".into());
        }
    }
    Ok(rows)
}

fn passages(prompt: &str) -> Result<Vec<RetrievedPassage>> {
    let mut hits = Vec::new();
    for block in prompt.split("<source id=\"S").skip(1) {
        let (idx, block) = block.split_once('"').ok_or("missing ID")?;
        let n = i64::try_from(hits.len())? + 1;
        if idx.parse::<i64>()? != n {
            return Err("unexpected source order".into());
        }
        let (_, block) = block.split_once(">\n").ok_or("missing source header")?;
        let (text, _) = block
            .split_once("\n</source>")
            .ok_or("missing source end")?;
        hits.push(RetrievedPassage {
            passage_id: PassageId::new(n),
            paper_id: PaperId::new(1),
            paper_title: "Replay".into(),
            year: None,
            page_start: 1,
            page_end: 1,
            section: None,
            text: unescape_source(text),
            char_start: 0,
            char_end: i64::try_from(text.len())?,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        });
    }
    if hits.is_empty() {
        return Err("no sources".into());
    }
    Ok(hits)
}

#[test]
#[ignore = "requires locally saved public benchmark prompts and completions"]
fn frozen_validation_replay() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/benchmarks");
    let requests = rows(&root.join("kaggle-qwen38-pilot/requests.jsonl"))?;
    assert_eq!(requests.len(), 20);
    for (model, file) in [
        (
            "qwen7",
            "kaggle-qwen38-pilot/results/qwen25-7b.results.jsonl",
        ),
        (
            "qwen27",
            "kaggle-qwen38-pilot/results/qwen38-27b.results.jsonl",
        ),
        (
            "oss",
            "kaggle-suite/groq-qasper-paired/matched-results.jsonl",
        ),
        (
            "groq27",
            "kaggle-suite/groq-qasper-paired/qwen38-matched-results.jsonl",
        ),
    ] {
        let answers = rows(&root.join(file))?;
        assert!(answers.keys().eq(requests.keys()));
        for (id, request) in &requests {
            let input = request["input"][0]["content"]
                .as_str()
                .ok_or("missing input")?;
            let (_, tail) = input.split_once("<question>").ok_or("missing question")?;
            let (question, _) = tail
                .split_once("</question>")
                .ok_or("missing question end")?;
            let hits = passages(input)?;
            let sources = AnswerSources::new(&hits);
            let raw = answers[id]["answer"].as_str().ok_or("missing reply")?;
            let (out, _) = sources.validate_chat(raw, false, 1, None, Some(question))?;
            for link in &out.citations {
                assert!(
                    sources
                        .resolve(&link.marker)
                        .is_some_and(|p| Some(p.passage_id) == link.passage_id)
                );
            }
            println!(
                "REPLAY {}",
                serde_json::json!({"model":model,"id":id,"question":question,"status":out.outcome,"answer":out.text,"citations":out.citations.len()})
            );
        }
    }
    Ok(())
}
