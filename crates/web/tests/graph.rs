#![cfg(feature = "ssr")]
mod support;

use domain::{
    dto::{ConnectionDetail, ConnectionEvidence, GraphView},
    enums::{MetadataSource, PaperStatus},
    ids::{ConnectionId, TopicId},
    values::PublicationYear,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{
    authors::AuthorRepo,
    papers::{NewPaper, PaperRepo},
    references::{NewReference, ReferenceRepo},
};
use support::{TestApp, TestResult};

async fn call<T: DeserializeOwned>(app: &TestApp, name: &str, args: Value) -> TestResult<T> {
    let response = app.post_json(&format!("/api/{name}"), &args).await?;
    assert!(response.status.is_success(), "{name}: {}", response.text()?);
    Ok(response.json()?)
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
