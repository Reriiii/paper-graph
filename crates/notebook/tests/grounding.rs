//! Offline integrity, retrieval and refusal checks for the Transformer grounding fixtures.

use std::{collections::HashSet, error::Error, fs, path::Path, sync::Arc};

use domain::{
    enums::{MetadataSource, PaperStatus},
    ids::TopicId,
    values::TopicName,
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use ingest::{
    chunk::{ChunkConfig, chunk},
    embed::{EmbedConfig, embed_paper},
};
use llm::stub::HashEmbedder;
use search::hybrid::{Retrieval, RetrievalConfig, Retriever};
use serde::Deserialize;
use store::{
    db::Db,
    papers::{NewPaper, PaperRepo},
    passages::PassageRepo,
    topics::TopicRepo,
};

const FIXTURE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/grounding/transformers"
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureSet {
    case: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    question: String,
    #[serde(default)]
    expect_cited: Vec<Anchor>,
    top_k: Option<usize>,
    #[serde(default)]
    must_refuse: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    source: String,
    contains: String,
}

#[test]
fn transformer_cases_reference_verbatim_anchors_and_cover_refusals() -> Result<(), Box<dyn Error>> {
    let fixture_dir = Path::new(FIXTURE_DIR);
    let cases_file = fixture_dir.join("cases.toml");
    let source_dir = fixture_dir.join("sources");
    let manifest = fs::read_to_string(&cases_file)
        .map_err(|error| format!("reading {}: {error}", cases_file.display()))?;
    let fixtures: FixtureSet = toml::from_str(&manifest)?;

    let mut ids = HashSet::new();
    let mut cited = 0;
    let mut refusals = 0;
    for case in &fixtures.case {
        let id = &case.id;
        assert!(
            !id.trim().is_empty() && ids.insert(id),
            "invalid case id {id:?}"
        );
        assert!(!case.question.trim().is_empty(), "{id}: missing question");
        assert_ne!(case.top_k, Some(0), "{id}: top_k must be positive");
        if case.must_refuse {
            assert!(
                case.expect_cited.is_empty(),
                "{id}: a refusal has citation anchors"
            );
            refusals += 1;
            continue;
        }

        assert!(
            !case.expect_cited.is_empty(),
            "{id}: missing citation anchors"
        );
        cited += 1;
        for anchor in &case.expect_cited {
            let filename = Path::new(&anchor.source);
            assert_eq!(
                filename.file_name().and_then(|name| name.to_str()),
                Some(anchor.source.as_str()),
                "{id}: expected a filename within the sources directory",
            );
            let path = source_dir.join(filename);
            let source = fs::read_to_string(&path)
                .map_err(|error| format!("{id}: reading {}: {error}", path.display()))?;
            assert!(
                !anchor.contains.trim().is_empty() && source.contains(&anchor.contains),
                "{id}: anchor {:?} is missing from {}",
                anchor.contains,
                anchor.source,
            );
        }
    }

    assert!(
        cited >= 10,
        "expected at least 10 cited cases, found {cited}"
    );
    assert!(
        refusals >= 3,
        "expected at least 3 refusal cases, found {refusals}"
    );
    Ok(())
}

// Read every source, including distractors that have no expected citations.
async fn index_sources(db: &Db, topic: TopicId, dir: &Path) -> Result<(), Box<dyn Error>> {
    let mut paths = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    let papers = PaperRepo::new(db.clone());
    let passages = PassageRepo::new(db.clone());
    let topics = TopicRepo::new(db.clone());
    let config = EmbedConfig {
        model: "hash".into(),
    };
    for path in paths {
        if path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid fixture name")?;
        let source = fs::read_to_string(&path)?.replace("\r\n", "\n");
        let blocks = source
            .trim()
            .split("\n\n")
            .map(|text| {
                let kind = if text.starts_with("## ") {
                    BlockKind::Heading { level: 2 }
                } else if text.starts_with("# ") {
                    BlockKind::Heading { level: 1 }
                } else {
                    BlockKind::Body
                };
                TextBlock {
                    text: text.into(),
                    kind,
                }
            })
            .collect();
        let doc = ExtractedDocument {
            info: Default::default(),
            page_count: 1,
            pages: vec![ExtractedPage { number: 1, blocks }],
            reference_start: None,
        };
        let paper = papers
            .insert(NewPaper::new(
                name,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, paper).await?;
        let ids = passages
            .replace_for_paper(paper, chunk(&doc, &ChunkConfig::default())?)
            .await?;
        assert!(!ids.is_empty(), "{name}: no passages");
        let count = embed_paper(&HashEmbedder, &passages, paper, &config).await?;
        assert_eq!(count, ids.len(), "{name}: missing embeddings");
        papers.set_status(paper, PaperStatus::Ready, None).await?;
    }
    Ok(())
}

#[tokio::test]
async fn grounding_retrieves_expected_passages_and_refuses_unrelated_questions()
-> Result<(), Box<dyn Error>> {
    let db = Db::open_in_memory()?;
    let topic = TopicRepo::new(db.clone())
        .create(TopicName::new("Transformers")?, None)
        .await?;
    let dir = Path::new(FIXTURE_DIR);
    index_sources(&db, topic, &dir.join("sources")).await?;
    let fixtures: FixtureSet = toml::from_str(&fs::read_to_string(dir.join("cases.toml"))?)?;
    let config = RetrievalConfig {
        embedding_model: "hash".into(),
        ..Default::default()
    };
    let default_k = config.top_n;
    let retriever = Retriever::new(db, Arc::new(HashEmbedder), config);
    let mut failures = Vec::new();
    let mut found = 0;
    let mut expected = 0;
    for case in fixtures.case {
        let id = case.id;
        let k = case.top_k.unwrap_or(default_k);
        let result = retriever.retrieve(topic, &[], &case.question).await?;
        // NotRelevant is the gate before answer generation. This harness has no answer model.
        if case.must_refuse {
            if matches!(result, Retrieval::NotRelevant { .. }) {
                println!("{id}: refused");
            } else {
                failures.push(format!("{id}: expected refusal"));
            }
            continue;
        }
        expected += case.expect_cited.len();
        let Retrieval::Hits {
            passages,
            degraded: false,
        } = result
        else {
            failures.push(format!("{id}: expected hybrid results"));
            continue;
        };
        for anchor in case.expect_cited {
            let rank = passages
                .iter()
                .take(k)
                .position(|p| p.paper_title == anchor.source && p.text.contains(&anchor.contains));
            if let Some(rank) = rank {
                found += 1;
                println!("{id}: rank {} of top {k}", rank + 1);
            } else {
                failures.push(format!(
                    "{id}: missing {:?} in {} at top {k}",
                    anchor.contains, anchor.source
                ));
            }
        }
    }
    println!("Anchor recall at fixture cutoffs: {found}/{expected}");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
