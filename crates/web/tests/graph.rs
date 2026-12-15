#![cfg(feature = "ssr")]
mod support;

use domain::{
    dto::{ConnectionDetail, ConnectionEvidence, GraphView},
    enums::{MetadataSource, PaperStatus, ReferenceSource},
    evidence_graph::EvidenceGraph,
    ids::{ConnectionId, TopicId},
    values::{PublicationYear, TopicName},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{
    authors::AuthorRepo,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult, fixtures_dir};

async fn call<T: DeserializeOwned>(app: &TestApp, name: &str, args: Value) -> TestResult<T> {
    let response = app.post_json(&format!("/api/{name}"), &args).await?;
    assert!(response.status.is_success(), "{name}: {}", response.text()?);
    Ok(response.json()?)
}

#[tokio::test]
async fn evidence_view_renders_scoped_comparisons_and_passage_links() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Expressions"})).await?;
    let topics = TopicRepo::new(app.state.db.clone());
    let papers = PaperRepo::new(app.state.db.clone());
    let passages = PassageRepo::new(app.state.db.clone());
    for (title, value) in [("First paper", "34.08%"), ("Second paper", "24.04%")] {
        let paper = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, paper).await?;
        let text = format!(
            "Table 1: Nested expressions\nDataset: MNE | Model: Cedar | Split: Test | Protocol: Official | ExpRate: {value}"
        );
        passages
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 5,
                    page_end: 5,
                    char_start: 0,
                    char_end: i64::try_from(text.len())?,
                    section: None,
                    text,
                    is_reference: false,
                }],
            )
            .await?;
        papers.set_status(paper, PaperStatus::Ready, None).await?;
    }
    let graph: EvidenceGraph = call(
        &app,
        "get_evidence_graph",
        json!({"topic_id":topic,"query":"MNE"}),
    )
    .await?;
    assert_eq!(graph.comparisons.len(), 1);
    let page = app
        .get(&format!("/topics/{topic}/graph?view=evidence"))
        .await?;
    let html = page.text()?;
    assert!(
        html.contains("Evidence connections") && html.contains("Cross-paper results"),
        "{html}"
    );
    assert!(html.contains("Different reported values") && html.contains("24.04%"));
    assert!(html.contains("aria-pressed=\"false\""));
    for source in graph.sources {
        assert!(html.contains(&format!(
            "/papers/{}?passage={}",
            source.paper, source.passage
        )));
    }
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn graph_reflects_topic_changes_filters_and_edits() -> TestResult {
    let app = TestApp::builder().build()?;
    let db = app.state.db.clone();
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Transformers"})).await?;
    let papers = PaperRepo::new(db.clone());
    let mut paper = NewPaper::new(
        "Scaling",
        PaperStatus::MetadataOnly,
        MetadataSource::Identifier,
    );
    paper.year = Some(PublicationYear::new(2019, 2026)?);
    let a = papers.insert(paper).await?;
    AuthorRepo::new(db.clone())
        .set_paper_authors(a, &["Ana García".into()])
        .await?;
    let mut target = NewPaper::new(
        "Attention",
        PaperStatus::MetadataOnly,
        MetadataSource::Identifier,
    );
    target.openalex_id = Some("W2242".into());
    let b = papers.insert(target).await?;
    ReferenceRepo::new(db)
        .replace_for_paper(
            a,
            vec![NewReference {
                ordinal: 1,
                raw_text: "W2242".into(),
                openalex_id: Some("W2242".into()),
                doi: None,
                arxiv_id: None,
                title_guess: None,
                first_author_guess: None,
                year_guess: None,
                source: domain::enums::ReferenceSource::Openalex,
            }],
        )
        .await?;
    let all = json!({"topic_id":topic,"filter":{}});
    for (id, count) in [(a, 1), (b, 2)] {
        call::<()>(
            &app,
            "add_paper_to_topic",
            json!({"topic_id":topic,"paper_id":id}),
        )
        .await?;
        let view: GraphView = call(&app, "get_graph", all.clone()).await?;
        assert_eq!(view.nodes.len(), count);
        assert_eq!(view.edges.len(), count - 1);
    }
    // A topic imported before graph processing has memberships but no layout.
    let legacy: TopicId = call(&app, "create_topic", json!({"name":"Archive"})).await?;
    let topics = store::topics::TopicRepo::new(app.state.db.clone());
    topics.add_paper(legacy, a).await?;
    topics.add_paper(legacy, b).await?;
    let args = json!({"topic_id":legacy,"filter":{}});
    let first: GraphView = call(&app, "get_graph", args.clone()).await?;
    assert_eq!(first.edges.len(), 1);
    assert_ne!(
        (first.nodes[0].x, first.nodes[0].y),
        (first.nodes[1].x, first.nodes[1].y)
    );
    assert_eq!(call::<GraphView>(&app, "get_graph", args).await?, first);
    let manual: ConnectionId = call(
        &app,
        "add_connection",
        json!({"topic_id":topic,"from":a,"to":b,"label":"extends","directed":true}),
    )
    .await?;
    let filtered: GraphView = call(
        &app,
        "get_graph",
        json!({"topic_id":topic,"filter":{"year_range":[2018,2020],"author":"garcia"}}),
    )
    .await?;
    assert_eq!(filtered.nodes.len(), 1);
    assert!(filtered.edges.is_empty());
    let cites: GraphView = call(
        &app,
        "get_graph",
        json!({"topic_id":topic,"filter":{"kinds":["cites"]}}),
    )
    .await?;
    assert_eq!(cites.edges.len(), 1);
    let auto = cites.edges[0].id;
    call::<()>(
        &app,
        "override_connection",
        json!({"connection_id":auto,"action":"hide"}),
    )
    .await?;
    call::<()>(
        &app,
        "pin_node",
        json!({"topic_id":topic,"paper_id":a,"x":32.,"y":56.}),
    )
    .await?;
    let updated: GraphView = call(&app, "get_graph", all.clone()).await?;
    assert_eq!(updated.edges.len(), 1);
    assert_eq!(updated.edges[0].id, manual);
    assert!(
        updated
            .nodes
            .iter()
            .any(|n| n.paper_id == a && n.pinned && n.x == 32. && n.y == 56.)
    );
    call::<()>(
        &app,
        "update_connection",
        json!({"connection_id":manual,"directed":false,"label":"inspired","note":"new note"}),
    )
    .await?;
    let detail: ConnectionDetail =
        call(&app, "get_connection", json!({"connection_id":manual})).await?;
    assert_eq!(
        detail.evidence,
        ConnectionEvidence::Manual {
            note: Some("new note".into())
        }
    );
    call::<()>(&app, "delete_connection", json!({"connection_id":manual})).await?;
    call::<()>(&app, "unpin_node", json!({"topic_id":topic,"paper_id":a})).await?;
    call::<()>(
        &app,
        "override_connection",
        json!({"connection_id":auto,"action":"restore"}),
    )
    .await?;
    let restored: GraphView = call(&app, "get_graph", all).await?;
    assert_eq!(restored.edges[0].id, auto);
    assert!(restored.nodes.iter().all(|n| !n.pinned));
    let page = app.get(&format!("/topics/{topic}/graph")).await?;
    assert!(page.status.is_success());
    let markup = page.text()?;
    assert!(markup.contains("graph-viewport"), "{markup}");
    assert!(markup.contains("Most connected"));
    assert!(markup.contains("graph-arrow"));
    Ok(())
}

#[tokio::test]
async fn shared_reference_pages_require_a_current_visible_topic_edge() -> TestResult {
    use domain::{enums::ReferenceSource, ids::PaperId};

    let app = TestApp::builder().build()?;
    let db = &app.state.db;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Shared references"})).await?;
    let other: TopicId = call(&app, "create_topic", json!({"name":"Another topic"})).await?;
    let papers = PaperRepo::new(db.clone());
    let references = ReferenceRepo::new(db.clone());
    let topics = store::topics::TopicRepo::new(db.clone());
    let mut pair = Vec::<PaperId>::new();
    for title in ["First study", "Second study"] {
        let paper = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::MetadataOnly,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, paper).await?;
        references
            .replace_for_paper(
                paper,
                (1..=3)
                    .map(|ordinal| NewReference {
                        ordinal,
                        raw_text: format!("{title} bibliography item {ordinal}"),
                        openalex_id: Some(format!("W{}", ordinal.min(2))),
                        doi: None,
                        arxiv_id: None,
                        title_guess: None,
                        first_author_guess: None,
                        year_guess: None,
                        source: ReferenceSource::Parsed,
                    })
                    .collect(),
            )
            .await?;
        pair.push(paper);
    }
    let filtered = json!({"topic_id":topic,"filter":{"kinds":["shared_references"]}});
    let graph: Value = call(&app, "get_graph", filtered.clone()).await?;
    assert_eq!(graph["nodes"].as_array().map(Vec::len), Some(2));
    let edge = &graph["edges"][0];
    assert_eq!(edge["shared_work_count"], 2);
    let identity = json!({"topic_id":topic,"connection_id":edge["id"],"kind":"shared_references","from":pair[0],"to":pair[1]});
    let page =
        |expected: Value, offset, limit| json!({"expected":expected,"offset":offset,"limit":limit});
    let first: Value = call(&app, "get_shared_references", page(identity.clone(), 0, 1)).await?;
    let second: Value = call(&app, "get_shared_references", page(identity.clone(), 1, 1)).await?;
    assert_eq!(first["work_count"], 2);
    assert_eq!(first["next_offset"], 1);
    assert_eq!(second["next_offset"], Value::Null);
    assert_ne!(
        first["matches"][0]["work_key"],
        second["matches"][0]["work_key"]
    );
    assert_eq!(second["matches"][0]["entries"][0]["ordinal"], 2);

    let wrong_topic = json!({"topic_id":other,"connection_id":edge["id"],"kind":"shared_references","from":pair[0],"to":pair[1]});
    for args in [page(wrong_topic, 0, 1), page(identity.clone(), 0, 51)] {
        assert!(
            !app.post_json("/api/get_shared_references", &args)
                .await?
                .status
                .is_success()
        );
    }
    call::<()>(
        &app,
        "override_connection",
        json!({"connection_id":edge["id"],"action":"hide"}),
    )
    .await?;
    assert!(
        !app.post_json("/api/get_shared_references", &page(identity.clone(), 0, 1))
            .await?
            .status
            .is_success()
    );
    call::<()>(
        &app,
        "override_connection",
        json!({"connection_id":edge["id"],"action":"restore"}),
    )
    .await?;
    references.replace_for_paper(pair[0], Vec::new()).await?;
    assert!(
        !app.post_json("/api/get_shared_references", &page(identity, 0, 1))
            .await?
            .status
            .is_success()
    );
    let rebuilt: Value = call(&app, "get_graph", filtered).await?;
    assert_eq!(rebuilt["edges"].as_array().map(Vec::len), Some(0));
    Ok(())
}

const DENSE_PAPER_COUNT: usize = 100;
const DENSE_WORK_COUNT: u32 = 21;

async fn seed_dense_topic(app: &TestApp) -> TestResult<TopicId> {
    let db = app.state.db.clone();
    let topics = TopicRepo::new(db.clone());
    let topic = topics
        .create(TopicName::new("Dense evidence")?, None)
        .await?;
    let papers = PaperRepo::new(db.clone());
    let references = ReferenceRepo::new(db);
    let shared_entries: Vec<_> = (1..=DENSE_WORK_COUNT)
        .map(|ordinal| NewReference {
            ordinal,
            raw_text: format!("Shared bibliography work {ordinal}"),
            openalex_id: Some(format!("W{ordinal}")),
            doi: None,
            arxiv_id: None,
            title_guess: None,
            first_author_guess: None,
            year_guess: None,
            source: ReferenceSource::Openalex,
        })
        .collect();
    for index in 0..DENSE_PAPER_COUNT {
        let mut paper = NewPaper::new(
            format!("Graph test paper {index}"),
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        );
        paper.doi = Some(format!("10.1234/paper-{index}").parse()?);
        let paper = papers.insert(paper).await?;
        topics.add_paper(topic, paper).await?;
        let mut entries = shared_entries.clone();
        if let Some(previous) = index.checked_sub(1) {
            entries.push(NewReference {
                ordinal: DENSE_WORK_COUNT + 1,
                raw_text: format!("Cites test paper {previous}"),
                doi: Some(format!("10.1234/paper-{previous}").parse()?),
                arxiv_id: None,
                openalex_id: None,
                title_guess: None,
                first_author_guess: None,
                year_guess: None,
                source: ReferenceSource::Parsed,
            });
        }
        references.replace_for_paper(paper, entries).await?;
    }
    Ok(topic)
}

#[tokio::test]
#[ignore = "performance check for a dense topic graph"]
async fn times_dense_topic_http_render_and_reference_paging() -> TestResult {
    use std::time::{Duration, Instant};

    use domain::{dto::SharedReferencePage, enums::ConnectionKind};

    let app = TestApp::builder().build()?;
    let topic = seed_dense_topic(&app).await?;

    let clock = Instant::now();
    let response = app.get(&format!("/topics/{topic}/graph")).await?;
    let cold_page = clock.elapsed();
    assert!(response.status.is_success());
    assert!(response.text()?.contains("graph-viewport"));

    let clock = Instant::now();
    let graph: GraphView = call(&app, "get_graph", json!({"topic_id":topic,"filter":{}})).await?;
    let warm_api = clock.elapsed();
    assert_eq!(graph.nodes.len(), DENSE_PAPER_COUNT);
    assert_eq!(
        graph.edges.len(),
        DENSE_PAPER_COUNT * (DENSE_PAPER_COUNT - 1) / 2 + DENSE_PAPER_COUNT - 1
    );
    let edge = graph
        .edges
        .iter()
        .find(|edge| edge.kind == ConnectionKind::SharedReferences)
        .ok_or("missing shared-reference edge")?;

    let clock = Instant::now();
    let page: SharedReferencePage = call(
        &app,
        "get_shared_references",
        json!({"expected":edge.identity(topic),"offset":20}),
    )
    .await?;
    let evidence_page = clock.elapsed();
    assert_eq!(page.work_count, DENSE_WORK_COUNT);
    assert_eq!(page.matches.len(), 1);
    assert_eq!(page.next_offset, None);
    println!(
        "Dense graph HTTP: cold SSR {cold_page:?}, warm graph API {warm_api:?}, evidence page {evidence_page:?}"
    );
    assert!(
        cold_page <= Duration::from_secs(3),
        "100-paper SSR graph took {cold_page:?}"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "serves a dense topic for interactive browser timing"]
async fn serve_dense_graph_fixture() -> TestResult {
    let site_root = fixtures_dir().join("../target/site").canonicalize()?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let app = TestApp::builder()
        .settings(|settings| settings.server.port = i64::from(address.port()))
        .site_root(site_root)
        .openai_key_configured(false)
        .build()?;
    let topic = seed_dense_topic(&app).await?;
    println!("Dense graph browser fixture http://{address}/topics/{topic}/graph");
    axum::serve(listener, app.router.clone())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[tokio::test]
async fn similar_evidence_requires_both_sources_then_survives_refresh() -> TestResult {
    use llm::stub::StubLanguageModel;
    use store::passages::{NewPassage, PassageRepo};
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Both use encoders [S1]."])
                .with_stream(["Both use encoders [S1, S2]."]),
        )
        .build()?;
    let db = &app.state.db;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Encoding"})).await?;
    let papers = PaperRepo::new(db.clone());
    let passages = PassageRepo::new(db.clone());
    let mut ids = vec![];
    for title in ["Model A", "Model B"] {
        let paper = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        let p = passages
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: 17,
                    section: None,
                    text: "We use encoders.".into(),
                    is_reference: false,
                }],
            )
            .await?;
        passages.set_embeddings(&[(p[0], vec![0.1; 512])]).await?;
        papers.set_status(paper, PaperStatus::Ready, None).await?;
        call::<()>(
            &app,
            "add_paper_to_topic",
            json!({"topic_id":topic,"paper_id":paper}),
        )
        .await?;
        ids.push(p[0]);
    }
    let graph: GraphView = call(&app, "get_graph", json!({"topic_id":topic,"filter":{}})).await?;
    assert!(app.stub_model.requests().is_empty());
    let args = json!({"connection_id":graph.edges[0].id});
    let invalid: ConnectionDetail = call(&app, "get_connection", args.clone()).await?;
    assert!(matches!(
        invalid.evidence,
        ConnectionEvidence::Similar {
            description: None,
            ..
        }
    ));
    let valid: ConnectionDetail = call(&app, "get_connection", args.clone()).await?;
    assert!(
        matches!(&valid.evidence,ConnectionEvidence::Similar{description:Some(_),cited_passage_ids,..} if cited_passage_ids==&ids)
    );
    graph::connections::rebuild(db, topic, 5).await?;
    let cached: ConnectionDetail = call(&app, "get_connection", args).await?;
    assert_eq!(cached, valid);
    let calls = app.stub_model.requests();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|c| c.request.context.operation
        == domain::enums::UsageOperation::LinkDescription
        && c.request.context.model == app.state.settings.models.utility_model));
    // The next graph rebuild may be pending while a paper is being reprocessed.
    passages
        .replace_for_paper(valid.papers[0].paper_id, vec![])
        .await?;
    let (_, stale) = store::connections::ConnectionRepo::new(db.clone())
        .detail(graph.edges[0].id)
        .await?;
    assert!(matches!(
        stale.evidence,
        ConnectionEvidence::Similar {
            description: None,
            cited_passage_ids,
            ..
        } if cited_passage_ids.is_empty()
    ));
    Ok(())
}
