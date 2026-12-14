//! Checks the shared source manager in the workspace and standalone Library.

#![cfg(feature = "ssr")]

mod support;

use axum::http::StatusCode;
use domain::{
    enums::{MetadataSource, PaperStatus},
    values::TopicName,
};
use serde_json::json;
use store::{
    papers::{NewPaper, PaperRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult};

#[tokio::test]
async fn library_routes_render_the_selected_topics_papers() -> TestResult {
    let app = TestApp::builder().build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let papers = PaperRepo::new(app.state.db.clone());
    let topic = topics.create(TopicName::new("Ecology")?, None).await?;
    let other = topics.create(TopicName::new("Physics")?, None).await?;
    let selected = papers
        .insert(NewPaper::new(
            "Ecology study",
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        ))
        .await?;
    let unrelated = papers
        .insert(NewPaper::new(
            "Physics study",
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        ))
        .await?;
    topics.add_paper(topic, selected).await?;
    topics.add_paper(other, unrelated).await?;
    let updated = app
        .post_json(
            "/api/update_paper_metadata",
            &json!({
                "paper_id": selected,
                "authors": ["Arden Moreno", "Dana Verma", "Leila Chen"],
                "year": 2021
            }),
        )
        .await?;
    assert!(updated.status.is_success());

    for path in [
        format!("/topics/{topic}"),
        format!("/topics/{topic}/library"),
    ] {
        let response = app.get(&path).await?;
        assert_eq!(response.status, StatusCode::OK);
        let html = response.text()?;
        assert!(html.contains("<h1>Ecology</h1>"), "{path}: {html}");
        assert!(html.contains("1 paper"));
        let (_, after_intake_start) = html.split_once("<details ").ok_or("missing paper intake")?;
        let (attributes, intake) = after_intake_start
            .split_once('>')
            .ok_or("unclosed intake tag")?;
        assert!(
            attributes.contains("class=\"library-intake\""),
            "{attributes}"
        );
        assert!(
            !attributes
                .split_whitespace()
                .any(|attribute| attribute == "open" || attribute.starts_with("open=")),
            "{attributes}"
        );
        let (intake, collection) = intake
            .split_once("class=\"library-collection\"")
            .ok_or("paper collection should follow intake")?;
        assert!(intake.contains("Add papers") && intake.contains("Import DOI or arXiv ID"));
        assert!(collection.contains("Ecology study"));
        let (_, byline) = collection
            .split_once("<details class=\"library-byline\">")
            .ok_or("missing collapsed author disclosure")?;
        let (summary, authors) = byline
            .split_once("</summary>")
            .ok_or("missing byline summary")?;
        assert!(summary.contains("Arden Moreno et al."));
        assert!(summary.contains("2021"));
        assert!(summary.contains("View more"));
        assert!(!summary.contains("Dana Verma"));
        assert!(authors.contains("Arden Moreno, Dana Verma, Leila Chen"));
        assert!(html.contains("Manage paper"));
        assert!(html.contains("Ecology study"), "{path}: {html}");
        if path.ends_with("/library") {
            assert!(html.contains(&format!("href=\"/papers/{selected}\"")));
        } else {
            assert!(collection.contains("class=\"source-title\""));
        }
        assert!(html.contains("Metadata only"));
        assert!(!html.contains("Physics study"));
    }

    let missing = app.get("/topics/9223372036854775807/library").await?;
    assert!(
        missing
            .text()?
            .contains("The requested topic was not found.")
    );
    Ok(())
}

#[tokio::test]
async fn chat_scope_only_includes_ready_topic_members_and_never_widens_a_bookmark() -> TestResult {
    let app = TestApp::builder().build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let papers = PaperRepo::new(app.state.db.clone());
    let topic = topics
        .create(TopicName::new("Selected topic")?, None)
        .await?;
    let ready = papers
        .insert(NewPaper::new(
            "Ready study",
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    let failed = papers
        .insert(NewPaper::new(
            "Locked study",
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    topics.add_paper(topic, ready).await?;
    topics.add_paper(topic, failed).await?;
    papers.set_status(ready, PaperStatus::Ready, None).await?;
    papers
        .set_status(
            failed,
            PaperStatus::Failed,
            Some(domain::error::ENCRYPTED_PDF_MESSAGE.into()),
        )
        .await?;
    let html = app
        .get(&format!("/topics/{topic}"))
        .await?
        .text()?
        .to_owned();
    assert!(html.contains("Use Ready study in chat"));
    assert!(!html.contains("Use Locked study in chat"));
    assert!(html.contains("Add unlocked PDF"));
    let scoped = app
        .get(&format!("/topics/{topic}/ask?paper={ready}"))
        .await?;
    assert!(scoped.text()?.contains("1 selected source · Ready study"));
    for unavailable in [
        failed.to_string(),
        "0".into(),
        "invalid".into(),
        String::new(),
    ] {
        let response = app
            .get(&format!("/topics/{topic}/ask?paper={unavailable}"))
            .await?;
        let html = response.text()?;
        assert!(
            html.contains("No selected sources are ready"),
            "{unavailable}: {html}"
        );
        assert!(!html.contains("All ready sources · 1"));
    }
    Ok(())
}

#[tokio::test]
async fn an_empty_topic_opens_intake_with_both_add_methods() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic = TopicRepo::new(app.state.db.clone())
        .create(TopicName::new("Empty topic")?, None)
        .await?;
    let response = app.get(&format!("/topics/{topic}/library")).await?;
    assert_eq!(response.status, StatusCode::OK);
    let html = response.text()?;
    let (_, intake) = html.split_once("<details ").ok_or("missing paper intake")?;
    let (attributes, intake) = intake.split_once('>').ok_or("unclosed intake tag")?;
    assert!(
        attributes.contains("class=\"library-intake\""),
        "{attributes}"
    );
    assert!(
        attributes
            .split_whitespace()
            .any(|attribute| attribute == "open" || attribute.starts_with("open=")),
        "{attributes}"
    );
    assert!(intake.contains("type=\"file\""));
    assert!(intake.contains("Import DOI or arXiv ID"));
    assert!(html.contains("This topic has no papers yet."));
    Ok(())
}
