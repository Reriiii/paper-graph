//! HTTP and SSR coverage for topic passage search.

#![cfg(feature = "ssr")]

mod support;

use axum::http::StatusCode;
use domain::{
    enums::{MetadataSource, PaperStatus},
    error::AppError,
    search::SearchResponse,
    values::{PublicationYear, TopicName},
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use serde_json::json;
use store::{
    authors::AuthorRepo,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult};
use tokio::fs;

#[tokio::test]
async fn search_without_a_key_filters_results_and_opens_their_source_passage() -> TestResult {
    let app = TestApp::builder().openai_key_configured(false).build()?;
    let db = &app.state.db;
    let topics = TopicRepo::new(db.clone());
    let topic = topics
        .create(TopicName::new("Search fixtures")?, None)
        .await?;
    let papers = PaperRepo::new(db.clone());
    let passages = PassageRepo::new(db.clone());
    let authors = AuthorRepo::new(db.clone());

    let extracted = app.state.data_dir.join("extracted");
    fs::create_dir_all(&extracted).await?;
    for (title, author, year, text) in [
        (
            "Café position paper",
            "Zoë Example",
            2020,
            "Café <em>position encoding</em>",
        ),
        (
            "Second ready paper",
            "Ada Example",
            2021,
            "Ordinal position encoding",
        ),
    ] {
        let paper = papers
            .insert(NewPaper {
                year: Some(PublicationYear::new(year, 2026)?),
                page_count: Some(1),
                ..NewPaper::new(title, PaperStatus::Processing, MetadataSource::Pdf)
            })
            .await?;
        topics.add_paper(topic, paper).await?;
        authors.set_paper_authors(paper, &[author.into()]).await?;
        passages
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: text.chars().count() as i64,
                    section: Some("Methods".into()),
                    text: text.into(),
                    is_reference: false,
                }],
            )
            .await?;
        let document = ExtractedDocument {
            info: Default::default(),
            page_count: 1,
            reference_start: None,
            pages: vec![ExtractedPage {
                number: 1,
                blocks: vec![TextBlock {
                    text: text.into(),
                    kind: BlockKind::Body,
                }],
            }],
        };
        fs::write(
            extracted.join(format!("{paper}.json")),
            serde_json::to_vec(&document)?,
        )
        .await?;
        papers.set_status(paper, PaperStatus::Ready, None).await?;
    }
    let metadata = papers
        .insert(NewPaper::new(
            "Metadata-only paper",
            PaperStatus::MetadataOnly,
            MetadataSource::User,
        ))
        .await?;
    topics.add_paper(topic, metadata).await?;
    let pending = papers
        .insert(NewPaper::new(
            "Pending vectors",
            PaperStatus::Processing,
            MetadataSource::User,
        ))
        .await?;
    topics.add_paper(topic, pending).await?;
    store::jobs::JobRepo::new(app.state.db.clone())
        .enqueue(pending, domain::enums::JobStage::Embed)
        .await?;

    let page = app.get(&format!("/topics/{topic}/search")).await?;
    assert_eq!(page.status, StatusCode::OK);
    let html = page.text()?;
    for text in [
        "Search terms",
        "Hybrid",
        "Keyword",
        "Filters",
        "Café position paper",
        "Second ready paper",
        "Pending vectors (indexing · keyword only)",
    ] {
        assert!(
            html.contains(text),
            "missing search control or option {text:?}"
        );
    }
    assert!(!html.contains("Metadata-only paper"));
    assert!(html.contains("<option value=\"Hybrid\" selected"));

    let mut request = json!({
        "topic_id": topic, "query": "\"position encoding\"", "mode": "Keyword", "filter": {}, "limit": 50,
    });
    let response = app.post_json("/api/search", &request).await?;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text()?);
    let unfiltered = response.json::<SearchResponse>()?;
    assert_eq!(unfiltered.hits.len(), 2);
    assert!(!unfiltered.degraded);

    request["mode"] = json!("Hybrid");
    request["filter"] = json!({"author": "zoe", "year_range": [2020, 2020]});
    let response = app.post_json("/api/search", &request).await?;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text()?);
    let filtered = response.json::<SearchResponse>()?;
    assert!(filtered.degraded);
    let [hit] = filtered.hits.as_slice() else {
        return Err(format!("unexpected search results: {filtered:?}").into());
    };
    assert_eq!(
        (
            hit.paper_title.as_str(),
            hit.page_start,
            hit.section.as_deref()
        ),
        ("Café position paper", 1, Some("Methods"))
    );
    assert_eq!(hit.snippet, "Café <em>position encoding</em>");

    let paper = app
        .get(&format!(
            "/papers/{}?passage={}",
            hit.paper_id, hit.passage_id
        ))
        .await?;
    assert_eq!(paper.status, StatusCode::OK);
    let html = paper.text()?;
    assert!(
        html.contains(
            "<mark id=\"selected-passage\">Café &lt;em&gt;position encoding&lt;/em&gt;</mark>"
        ),
        "{html}"
    );
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn search_rejects_invalid_arguments_and_missing_topics() -> TestResult {
    let app = TestApp::builder().build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let topic = topics
        .create(TopicName::new("Search validation")?, None)
        .await?;
    let valid = json!({"topic_id": topic, "query": "encoding", "mode": "Keyword", "filter": {}, "limit": 50});

    for (field, value, error_field) in [
        ("query", json!("  "), "query"),
        ("limit", json!(51), "limit"),
        ("filter", json!({"year_range": [2021, 2020]}), "year_range"),
        ("mode", json!("Other"), "request"),
    ] {
        let mut request = valid.clone();
        request[field] = value;
        let response = app.post_json("/api/search", &request).await?;
        assert!(!response.status.is_success(), "{request:?}");
        assert!(
            matches!(response.json::<AppError>()?, AppError::Validation { field, .. } if field == error_field)
        );
    }

    topics.delete(topic).await?;
    let response = app.post_json("/api/search", &valid).await?;
    assert!(!response.status.is_success());
    assert_eq!(response.json::<AppError>()?, AppError::not_found("topic"));
    Ok(())
}
