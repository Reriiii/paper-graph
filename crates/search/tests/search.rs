//! Offline passage-search contracts using the Transformer grounding fixtures.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use domain::{
    enums::UsageOperation,
    error::AppError,
    ids::{PaperId, PassageId, TopicId},
    search::{SearchFilter, SearchMode},
};
use futures::future::BoxFuture;
use llm::{
    stub::HashEmbedder,
    traits::{CallContext, Embedder, EmbeddingRequest, EmbeddingResponse, ModelError},
};
use rusqlite::params;
use search::{hybrid::RetrievalConfig, service::SearchService};
use store::{authors::AuthorRepo, db::Db, embedding, passages::PassageRepo};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TOPIC: TopicId = TopicId::new(1);
const POSITION_PAPER: PaperId = PaperId::new(2);
const POSITION_ANCHOR: &str = "positional vectors to token embeddings";
const POSITION_PARAPHRASE: &str = "distinguishing identical words by absolute order";

const ATTENTION: &str = include_str!(
    "../../../fixtures/grounding/transformers/sources/scaled-dot-product-attention.md"
);
const POSITION: &str =
    include_str!("../../../fixtures/grounding/transformers/sources/position-encodings.md");
const NORMALIZATION: &str = include_str!(
    "../../../fixtures/grounding/transformers/sources/layer-normalization-and-residuals.md"
);
const BERT: &str = include_str!(
    "../../../fixtures/grounding/transformers/sources/bert-masked-language-modeling.md"
);

async fn grounding_fixture() -> TestResult<Db> {
    let db = Db::open_in_memory()?;
    let rows = [
        (1, ATTENTION, "Scaled dot-product attention scores"),
        (2, POSITION, POSITION_ANCHOR),
        (3, NORMALIZATION, "leave an identity path"),
        (4, BERT, "selected input positions"),
        (4, BERT, "random vocabulary token"),
    ]
    .into_iter()
    .map(|(paper, source, anchor)| {
        let passage = source
            .split("\n\n")
            .find(|p| p.contains(anchor))
            .ok_or(anchor)?;
        Ok((paper, passage.replace('\n', " ")))
    })
    .collect::<Result<Vec<_>, &str>>()?;
    let config = RetrievalConfig::default();
    let response = HashEmbedder
        .embed(&EmbeddingRequest {
            context: CallContext {
                topic_id: Some(TOPIC),
                operation: UsageOperation::Embed,
                model: config.embedding_model,
            },
            dimensions: embedding::EMBEDDING_DIMS,
            inputs: rows
                .iter()
                .map(|(_, passage)| {
                    if passage.contains(POSITION_ANCHOR) {
                        // Simulate a semantic model mapping differently worded inputs to the same vector.
                        POSITION_PARAPHRASE.into()
                    } else {
                        passage.clone()
                    }
                })
                .collect(),
        })
        .await?;
    db.call(move |conn| {
        conn.execute_batch("INSERT INTO topic (id,name,name_key,created_at,updated_at) VALUES (1,'Transformers','transformers','2020-01-01T00:00:00Z','2020-01-01T00:00:00Z');
            INSERT INTO paper (id,title,status,metadata_source,created_at,updated_at) VALUES
            (1,'Attention','ready','user','',''),(2,'Position Encodings','ready','user','',''),
            (3,'Layer Normalization','ready','user','',''),(4,'BERT','ready','user','','');
            INSERT INTO topic_paper VALUES (1,1,''),(1,2,''),(1,3,''),(1,4,'');")?;
        for (page, ((paper, text), vector)) in (2_i64..).zip(rows.into_iter().zip(response.embeddings)) {
            conn.execute("INSERT INTO passage (paper_id,ordinal,page_start,page_end,char_start,char_end,section,text,embedding,in_references)
                VALUES (?1,?2,?2,?2,0,?3,'Methods',?4,?5,0)",
                params![paper, page, text.chars().count() as i64, text, embedding::encode(&vector)?])?;
        }
        Ok(())
    }).await?;
    Ok(db)
}

#[tokio::test]
async fn early_keyword_hits_require_active_enrichment_and_stay_in_scope() -> TestResult {
    let db = grounding_fixture().await?;
    db.call(|conn| {
        conn.execute_batch(
            "UPDATE paper SET status='processing' WHERE id=1;
            INSERT INTO topic (id,name,name_key,created_at,updated_at)
                SELECT 2,'Other','other',created_at,updated_at FROM topic WHERE id=1;
            INSERT INTO job (paper_id,stage,status,updated_at) VALUES (1,'metadata','running','');",
        )?;
        Ok(())
    })
    .await?;
    let service = SearchService::new(db.clone(), RetrievalConfig::default(), None);
    let check = |topic, mode| {
        let service = &service;
        async move {
            let result = service
                .search(topic, "Scaled", mode, &SearchFilter::default(), 5)
                .await?;
            Ok::<_, AppError>(result.hits.len())
        }
    };
    assert_eq!(check(TOPIC, SearchMode::Keyword).await?, 1);
    assert_eq!(check(TopicId::new(2), SearchMode::Keyword).await?, 0);
    assert_eq!(check(TOPIC, SearchMode::Hybrid).await?, 0);
    db.call(|conn| {
        conn.execute("UPDATE job SET stage='extract'", [])?;
        Ok(())
    })
    .await?;
    assert_eq!(check(TOPIC, SearchMode::Keyword).await?, 0);
    Ok(())
}

#[tokio::test]
async fn hybrid_ranks_grounding_fixtures_in_top_five_and_preserves_citations() -> TestResult {
    let db = grounding_fixture().await?;
    let search = SearchService::new(
        db.clone(),
        RetrievalConfig::default(),
        Some(Arc::new(HashEmbedder)),
    );
    let passages = PassageRepo::new(db);

    for (query, paper_title, page, anchor) in [
        (
            "dot-product attention",
            "Attention",
            2,
            "Scaled dot-product attention scores",
        ),
        (
            "positional vectors",
            "Position Encodings",
            3,
            POSITION_ANCHOR,
        ),
        (
            "identity path",
            "Layer Normalization",
            4,
            "leave an identity path",
        ),
        (
            "selected input positions",
            "BERT",
            5,
            "selected input positions",
        ),
        (
            "random vocabulary token",
            "BERT",
            6,
            "random vocabulary token",
        ),
    ] {
        let result = search
            .search(
                TOPIC,
                query,
                SearchMode::Hybrid,
                &SearchFilter::default(),
                5,
            )
            .await?;
        assert!(!result.degraded, "{query}");
        assert!(
            result
                .hits
                .windows(2)
                .all(|ranked| ranked[0].score >= ranked[1].score)
        );
        let hit = result
            .hits
            .iter()
            .find(|hit| hit.paper_title == paper_title && hit.page_start == page)
            .ok_or(query)?;
        assert_eq!(hit.section.as_deref(), Some("Methods"));
        let source = passages.get(hit.passage_id).await?;
        assert_eq!(source.paper_id, hit.paper_id);
        assert!(source.text.contains(anchor), "{query}: {source:?}");
    }
    Ok(())
}

#[tokio::test]
async fn hybrid_can_find_a_paraphrase_without_keywords_and_skip_unrelated_passages() -> TestResult {
    let db = grounding_fixture().await?;
    let search = SearchService::new(
        db.clone(),
        RetrievalConfig::default(),
        Some(Arc::new(HashEmbedder)),
    );
    let filter = SearchFilter::default();
    let keywords = search
        .search(TOPIC, POSITION_PARAPHRASE, SearchMode::Keyword, &filter, 5)
        .await?;
    assert!(keywords.hits.is_empty());
    let hybrid = search
        .search(TOPIC, POSITION_PARAPHRASE, SearchMode::Hybrid, &filter, 5)
        .await?;
    let first = hybrid.hits.first().ok_or("missed semantic match")?;
    assert_eq!(first.paper_id, POSITION_PAPER);
    assert!(
        PassageRepo::new(db)
            .get(first.passage_id)
            .await?
            .text
            .contains(POSITION_ANCHOR)
    );
    assert!(!hybrid.degraded);
    let unrelated = search
        .search(TOPIC, "pterodactyl fossil", SearchMode::Hybrid, &filter, 5)
        .await?;
    assert!(unrelated.hits.is_empty());
    assert!(!unrelated.degraded);
    Ok(())
}

async fn keyword_fixture() -> TestResult<Db> {
    let db = Db::open_in_memory()?;
    db.call(|conn| {
        conn.execute_batch("INSERT INTO topic (id,name,name_key,created_at,updated_at) VALUES
            (1,'Topic','topic','2020-01-01T00:00:00Z','2020-01-01T00:00:00Z'),
            (2,'Other topic','other topic','2020-01-01T00:00:00Z','2020-01-01T00:00:00Z');
            INSERT INTO paper (id,title,year,status,metadata_source,created_at,updated_at) VALUES
            (1,'Café training',2018,'ready','user','',''), (2,'Vector models',2021,'ready','user','',''),
            (3,'Reference only',2018,'ready','user','',''), (4,'Other topic',2018,'ready','user','',''),
            (5,'Metadata only',2021,'metadata_only','user','',''), (6,'Processing',2021,'processing','user','','');
            INSERT INTO topic_paper VALUES (1,1,''),(1,2,''),(1,3,''),(2,4,''),(1,5,''),(1,6,'');")?;
        let mut weights = [0_f32; embedding::EMBEDDING_DIMS];
        if let Some(first) = weights.first_mut() { *first = 1.0; }
        let vector = embedding::encode(&weights)?;
        for id in 1..=6 {
            let body = if id == 2 { "Café normalized vector".to_owned() } else { format!("{} Café vector", "背景🙂. ".repeat(20)) };
            conn.execute("INSERT INTO passage (id,paper_id,ordinal,page_start,page_end,char_start,char_end,text,embedding,in_references)
                VALUES (?1,?1,0,3,3,0,?2,?3,?4,?5)", params![id,body.chars().count() as i64,body,vector,id == 3])?;
        }
        Ok(())
    }).await?;
    let authors = AuthorRepo::new(db.clone());
    authors
        .set_paper_authors(PaperId::new(1), &["Zoë Núñez".into()])
        .await?;
    authors
        .set_paper_authors(PaperId::new(2), &["Ada Example".into()])
        .await?;
    // All excluded candidates also match an author prefix and contain the exact query.
    for id in 3..=6 {
        authors
            .set_paper_authors(PaperId::new(id), &["Zoë Núñez".into()])
            .await?;
    }
    Ok(db)
}

#[tokio::test]
async fn keyword_recovery_keeps_scope_and_quoted_phrases() -> TestResult {
    let db = keyword_fixture().await?;
    db.call(|conn| {
        conn.execute(
            "UPDATE passage SET text = 'Hieu suat 82%, tam dong' WHERE id IN (1, 4)",
            [],
        )?;
        Ok(())
    })
    .await?;
    let search = SearchService::new(db, RetrievalConfig::default(), None);
    let filter = SearchFilter {
        paper_ids: Some(vec![PaperId::new(1)]),
        ..SearchFilter::default()
    };
    for query in ["hiệu suất", "tấm đồng", "What is the value for 82 percent?"] {
        let result = search
            .search(TOPIC, query, SearchMode::Keyword, &filter, 5)
            .await?;
        assert!(result.relaxed, "{query}");
        let [hit] = result.hits.as_slice() else {
            return Err(format!("{result:?}").into());
        };
        assert_eq!(hit.paper_id, PaperId::new(1));
        assert!(hit.snippet.contains("Hieu suat"));
        assert!(!hit.highlights.is_empty());
    }
    for query in [
        "\"what is the value for 82 percent?\"",
        "vector?",
        "82 missing",
    ] {
        let result = search
            .search(TOPIC, query, SearchMode::Keyword, &filter, 5)
            .await?;
        assert!(result.hits.is_empty() && !result.relaxed);
    }
    let exact = search
        .search(TOPIC, "82", SearchMode::Keyword, &filter, 5)
        .await?;
    assert!(!exact.relaxed && exact.hits.len() == 1);
    Ok(())
}

#[tokio::test]
async fn keyword_search_runs_without_embedder_and_highlights_literal_phrases() -> TestResult {
    let search = SearchService::new(keyword_fixture().await?, RetrievalConfig::default(), None);
    let response = search
        .search(
            TOPIC,
            "\"cafe vector\"",
            SearchMode::Keyword,
            &SearchFilter::default(),
            50,
        )
        .await?;
    assert!(!response.degraded);
    let [hit] = response.hits.as_slice() else {
        return Err(format!("unexpected phrase hits: {response:?}").into());
    };
    assert_eq!(hit.passage_id, PassageId::new(1));
    assert_eq!(
        (hit.paper_title.as_str(), hit.page_start),
        ("Café training", 3)
    );
    assert!(hit.snippet.starts_with('…'));
    let highlighted: Vec<String> = hit
        .highlights
        .iter()
        .map(|range| {
            hit.snippet
                .chars()
                .skip(range.start)
                .take(range.end - range.start)
                .collect()
        })
        .collect();
    assert_eq!(highlighted, ["Café", "vector"]);
    Ok(())
}

#[tokio::test]
async fn filters_narrow_both_modes_and_exclude_non_ready_foreign_and_reference_passages()
-> TestResult {
    let search = SearchService::new(
        keyword_fixture().await?,
        RetrievalConfig::default(),
        Some(Arc::new(HashEmbedder)),
    );
    for mode in [SearchMode::Keyword, SearchMode::Hybrid] {
        for (filter, expected) in [
            (SearchFilter::default(), vec![1, 2]),
            (
                SearchFilter {
                    paper_ids: Some(vec![PaperId::new(1), PaperId::new(4), PaperId::new(5)]),
                    ..Default::default()
                },
                vec![1],
            ),
            (
                SearchFilter {
                    author: Some(" ZOE NÚ ".into()),
                    ..Default::default()
                },
                vec![1],
            ),
            (
                SearchFilter {
                    year_range: Some((2021, 2021)),
                    ..Default::default()
                },
                vec![2],
            ),
            (
                SearchFilter {
                    author: Some("zoe".into()),
                    year_range: Some((2021, 2021)),
                    ..Default::default()
                },
                vec![],
            ),
        ] {
            let response = search
                .search(TOPIC, "cafe vector", mode, &filter, 5)
                .await?;
            let mut papers: Vec<_> = response.hits.iter().map(|hit| hit.paper_id.get()).collect();
            papers.sort_unstable();
            assert_eq!(papers, expected, "{mode:?}, {filter:?}");
        }
    }
    Ok(())
}

#[derive(Default)]
struct UnavailableEmbedder(AtomicUsize);

impl Embedder for UnavailableEmbedder {
    fn embed<'a>(
        &'a self,
        _: &'a EmbeddingRequest,
    ) -> BoxFuture<'a, Result<EmbeddingResponse, ModelError>> {
        self.0.fetch_add(1, Ordering::Relaxed);
        Box::pin(async { Err(ModelError::MissingApiKey) })
    }
}

#[tokio::test]
async fn hybrid_falls_back_to_identical_keyword_results_after_embedding_failure() -> TestResult {
    let embedder = Arc::new(UnavailableEmbedder::default());
    let search = SearchService::new(
        keyword_fixture().await?,
        RetrievalConfig::default(),
        Some(embedder.clone()),
    );
    let filter = SearchFilter::default();
    let keyword = search
        .search(TOPIC, "cafe vector", SearchMode::Keyword, &filter, 1)
        .await?;
    assert_eq!(embedder.0.load(Ordering::Relaxed), 0);
    assert_eq!(keyword.hits.len(), 1);
    let hybrid = search
        .search(TOPIC, "cafe vector", SearchMode::Hybrid, &filter, 1)
        .await?;
    assert_eq!(embedder.0.load(Ordering::Relaxed), 1);
    assert!(hybrid.degraded);
    assert_eq!(hybrid.hits, keyword.hits);
    assert!(
        matches!(search.search(TOPIC, "cafe vector", SearchMode::Hybrid, &filter, 51).await,
        Err(AppError::Validation { field, .. }) if field == "limit")
    );
    assert_eq!(embedder.0.load(Ordering::Relaxed), 1);
    Ok(())
}
