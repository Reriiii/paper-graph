//! Analysis and note HTTP contracts against the production router with scripted generation.
#![cfg(feature = "ssr")]
mod support;
use domain::{
    dto::{AnswerEvent, Cell, ComparisonTable},
    enums::{MetadataSource, Outcome, PaperStatus},
    ids::{NoteId, TopicId},
    notes::{Note, NoteSummary},
};
use llm::{stub::StubLanguageModel, traits::ModelError};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult};

async fn call<T: DeserializeOwned>(app: &TestApp, name: &str, args: Value) -> TestResult<T> {
    let r = app.post_json(&format!("/api/{name}"), &args).await?;
    assert!(r.status.is_success(), "{name}: {}", r.text()?);
    Ok(r.json()?)
}

#[tokio::test]
async fn analysis_shortcuts_open_controls_without_generating() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Analysis"})).await?;
    let db = app.state.db.clone();
    let papers = PaperRepo::new(db.clone());
    let paper = papers
        .insert(NewPaper::new(
            "Selected study",
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    TopicRepo::new(db).add_paper(topic, paper).await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    for (tool, section) in [
        ("summary", "summarize-paper"),
        ("compare", "compare-papers"),
        ("overview", "topic-overview"),
    ] {
        let response = app
            .get(&format!("/topics/{topic}/notes?tool={tool}&paper={paper}"))
            .await?;
        let html = response.text()?;
        let (_, control) = html
            .split_once(&format!("id=\"{section}\""))
            .ok_or("missing requested analysis control")?;
        assert!(
            control
                .split_once('>')
                .is_some_and(|(attributes, _)| attributes.contains("open")),
            "{section}: {html}"
        );
        assert!(html.contains(&format!("value=\"{paper}\" selected")));
        assert!(html.contains("Saved notes"));
    }
    let unknown = app
        .get(&format!("/topics/{topic}/notes?tool=unknown"))
        .await?;
    assert!(unknown.text()?.contains("<legend>Analyze papers</legend>"));
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn generate_save_reopen_and_manage_notes_in_topic() -> TestResult {
    let model=StubLanguageModel::new().with_stream(["Problem: Text [S1].\n\nMethod: Attention [S1].\n\nData: Documents [S1].\n\nFindings: Improved accuracy [S1].\n\nLimitations: Short inputs [S1]."]).with_json(support::review(&[("Text","text"),("Attention","Attention"),("Documents","documents"),("Improved accuracy","improved text accuracy"),("Short inputs","short inputs")]))
        .with_stream(["Themes: Attention [S1].\n\nGroups of papers: Text [S1].\n\nOpen questions: Longer inputs [S1]."]).with_json(support::review(&[("Attention","Attention"),("Text","text"),("Longer inputs","short inputs")]))
        .with_json(json!({"rows":[{"paper_id":1,"cells":{"Method":{"text":"Attention","sources":["S1"]},"Evaluation conditions":{"text":"Short document inputs","sources":["S1"]}}},{"paper_id":2,"cells":{"Method":"NOT_REPORTED","Evaluation conditions":"NOT_REPORTED"}}]}))
        .with_error(ModelError::Timeout);
    let app = TestApp::builder().stub_model(model).build()?;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Attention"})).await?;
    let other: TopicId = call(&app, "create_topic", json!({"name":"Unrelated"})).await?;
    let db = &app.state.db;
    let papers = PaperRepo::new(db.clone());
    let mut ids = vec![];
    for title in ["Small model", "Large model"] {
        let paper = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        TopicRepo::new(db.clone()).add_paper(topic, paper).await?;
        let text = "Attention method improved text accuracy on documents with short inputs.";
        PassageRepo::new(db.clone())
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: i64::try_from(text.len())?,
                    section: None,
                    text: text.into(),
                    is_reference: false,
                }],
            )
            .await?;
        papers.set_status(paper, PaperStatus::Ready, None).await?;
        ids.push(paper);
    }
    for (endpoint, kind, args) in [
        (
            "summarize_paper",
            "summary",
            json!({"topic_id":topic,"paper_id":ids[0]}),
        ),
        ("topic_overview", "overview", json!({"topic_id":topic})),
    ] {
        let r = app.post_json(&format!("/api/{endpoint}"), &args).await?;
        assert!(r.status.is_success(), "{}", r.text()?);
        let events = r
            .text()?
            .lines()
            .map(serde_json::from_str::<AnswerEvent>)
            .collect::<Result<Vec<_>, _>>()?;
        let Some(AnswerEvent::Started { message_id, .. }) = events.first() else {
            return Err(format!("{events:?}").into());
        };
        assert!(
            matches!(
                events.last(),
                Some(AnswerEvent::Completed {
                    outcome: Outcome::Answered,
                    ..
                })
            ),
            "{events:?}"
        );
        let mut args =
            json!({"topic_id":other,"title":kind,"kind":kind,"from_message_id":message_id});
        assert!(
            !app.post_json("/api/save_note", &args)
                .await?
                .status
                .is_success()
        );
        args["topic_id"] = json!(topic);
        let note: NoteId = call(&app, "save_note", args).await?;
        let loaded: Note = call(&app, "get_note", json!({"note_id":note})).await?;
        assert_eq!(loaded.source_message_id, Some(*message_id));
        assert!(loaded.citations[0].passage_id.is_some());
    }
    let comparison: ComparisonTable = call(
        &app,
        "compare_papers",
        json!({"topic_id":topic,"paper_ids":ids,"aspects":["Method", "Evaluation conditions"]}),
    )
    .await?;
    assert!(matches!(&comparison.cells[0][0], Cell::Cited { .. }));
    assert!(
        matches!(&comparison.cells[0][1], Cell::Cited { text, citations }
        if text == "Short document inputs" && citations.iter().all(|citation| citation.paper_id == Some(ids[0])))
    );
    assert_eq!(comparison.cells[1][0], Cell::NotReported);
    let args = json!({"topic_id":topic,"paper_ids":ids,"aspects":["Evaluation conditions"]});
    let requests = app.stub_model.requests().len();
    let mut cross_topic = args.clone();
    cross_topic["topic_id"] = json!(other);
    papers
        .set_status(ids[1], PaperStatus::Processing, None)
        .await?;
    for (args, unavailable) in [(&cross_topic, ids[0]), (&args, ids[1])] {
        let response = app.post_json("/api/compare_papers", args).await?;
        assert!(!response.status.is_success());
        assert!(
            response
                .text()?
                .contains(&format!("Paper {unavailable} is unavailable"))
        );
    }
    assert_eq!(app.stub_model.requests().len(), requests);
    papers.set_status(ids[1], PaperStatus::Ready, None).await?;
    let failed = app.post_json("/api/compare_papers", &args).await?;
    assert!(!failed.status.is_success());
    assert_eq!(app.stub_model.requests().len(), requests + 1);
    let mut forged = comparison.clone();
    if let Cell::Cited { citations, .. } = &mut forged.cells[0][0] {
        citations[0].quote = "A passage the paper never contained.".into();
    }
    let rejected = app
        .post_json(
            "/api/save_note",
            &json!({
                "topic_id":topic, "kind":"comparison", "title":"Forged", "comparison":forged
            }),
        )
        .await?;
    assert!(!rejected.status.is_success());
    let table: NoteId = call(
        &app,
        "save_note",
        json!({"topic_id":topic,"kind":"comparison","title":"Methods","comparison":comparison}),
    )
    .await?;
    let loaded: Note = call(&app, "get_note", json!({"note_id":table})).await?;
    assert_eq!(loaded.comparison, Some(comparison));
    let note: NoteId = call(
        &app,
        "save_note",
        json!({"topic_id":topic,"kind":"freeform","title":"My note","content":"Notes"}),
    )
    .await?;
    call::<()>(
        &app,
        "update_note",
        json!({"note_id":note,"title":"Revised","content":"New body"}),
    )
    .await?;
    let saved: Note = call(&app, "get_note", json!({"note_id":note})).await?;
    assert_eq!(saved.content, "New body");
    assert_eq!(saved.summary.title, "Revised");
    let page = app
        .get(&format!("/topics/{topic}/notes?paper={}", ids[1]))
        .await?;
    let html = page.text()?;
    assert!(html.contains("Revised"));
    assert!(html.contains("Summarize paper"));
    assert!(html.contains("Generate comparison"));
    assert!(html.contains("Topic overview"));
    assert!(html.split("<option").any(|part| {
        part.split_once("</option>").is_some_and(|(option, _)| {
            option.contains("selected") && option.contains("Large model")
        })
    }));
    call::<()>(&app, "delete_note", json!({"note_id":note})).await?;
    let listed: Vec<NoteSummary> = call(&app, "list_notes", json!({"topic_id":topic})).await?;
    assert_eq!(listed.len(), 3);
    Ok(())
}

#[tokio::test]
async fn malformed_selection_and_forged_analysis_fail_before_generation() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic: TopicId = call(&app, "create_topic", json!({"name":"Empty"})).await?;
    for (path, args) in [
        (
            "compare_papers",
            json!({"topic_id":topic,"paper_ids":[1,1],"aspects":["Method"]}),
        ),
        (
            "compare_papers",
            json!({"topic_id":topic,"paper_ids":[1,2],"aspects":[]}),
        ),
        (
            "save_note",
            json!({"topic_id":topic,"kind":"summary","content":"Claim [S1]","title":"Fabricated"}),
        ),
    ] {
        let r = app.post_json(&format!("/api/{path}"), &args).await?;
        assert!(!r.status.is_success());
    }
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}
