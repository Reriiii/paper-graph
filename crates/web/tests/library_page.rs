//! Checks that both library routes load the selected topic during SSR.

#![cfg(feature = "ssr")]

mod support;

use axum::http::StatusCode;
use domain::{
    enums::{MetadataSource, PaperStatus},
    values::TopicName,
};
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
        assert!(html.contains("Manage paper"));
        assert!(html.contains("Ecology study"), "{path}: {html}");
        assert!(html.contains(&format!("href=\"/papers/{selected}\"")));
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
