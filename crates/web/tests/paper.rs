//! In-process SSR tests for the paper detail route.

#![cfg(feature = "ssr")]

mod support;

use axum::{body::Bytes, http::StatusCode};
use domain::{
    enums::{MetadataSource, PaperStatus, ReferenceMatchMethod, ReferenceSource},
    values::{ArxivId, Doi, PublicationYear, TopicName},
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use sha2::{Digest, Sha256};
use store::{
    authors::AuthorRepo,
    files::FileStore,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult};
use tokio::fs;

#[tokio::test]
async fn renders_the_paper_and_the_selected_passage() -> TestResult {
    let app = TestApp::builder().build()?;
    let db = &app.state.db;
    let papers = PaperRepo::new(db.clone());
    let paper = papers
        .insert(NewPaper {
            year: Some(PublicationYear::new(2020, 2026)?),
            abstract_text: Some("Example <em>abstract</em>".into()),
            doi: Some(Doi::parse("10.1234/sample#section")?),
            arxiv_id: Some(ArxivId::parse("2001.01234")?),
            ..NewPaper::new("Cited paper", PaperStatus::Processing, MetadataSource::Pdf)
        })
        .await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    AuthorRepo::new(db.clone())
        .set_paper_authors(paper, &["Jane Doe".into(), "Joe Doe".into()])
        .await?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Physics")?, None).await?;
    topics.add_paper(topic, paper).await?;

    let cited = papers
        .insert(NewPaper::new(
            "Reference",
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        ))
        .await?;
    let references = ReferenceRepo::new(db.clone());
    let matched = NewReference {
        ordinal: 1,
        raw_text: "Doe et al. <reference>".into(),
        doi: None,
        arxiv_id: None,
        openalex_id: None,
        title_guess: None,
        first_author_guess: None,
        year_guess: None,
        source: ReferenceSource::Parsed,
    };
    references
        .replace_for_paper(
            paper,
            vec![
                matched.clone(),
                NewReference {
                    ordinal: 2,
                    raw_text: "Unmatched <reference>".into(),
                    ..matched
                },
            ],
        )
        .await?;
    let entries = references.list_for_paper(paper).await?;
    let [reference, _] = entries.as_slice() else {
        return Err("expected two references".into());
    };
    references
        .set_match(reference.id, Some(cited), Some(ReferenceMatchMethod::Title))
        .await?;

    let pdf = b"%PDF-1.7\n";
    let temp_path = app.state.data_dir.join("staged.pdf");
    fs::write(&temp_path, pdf).await?;
    FileStore::new(db.clone(), app.state.data_dir.join("files"))
        .store_file(
            paper,
            &temp_path,
            &format!("{:x}", Bytes::copy_from_slice(&Sha256::digest(pdf))),
            "Paper.pdf",
            pdf.len() as u64,
        )
        .await?;
    let extracted = app.state.data_dir.join("extracted");
    fs::create_dir_all(&extracted).await?;
    let doc = ExtractedDocument {
        info: Default::default(),
        page_count: 2,
        pages: [(1, "Aé"), (2, "雪 <em>text</em>")]
            .into_iter()
            .map(|(number, text)| ExtractedPage {
                number,
                blocks: vec![TextBlock {
                    text: text.into(),
                    kind: BlockKind::Body,
                }],
            })
            .collect(),
        reference_start: None,
    };
    fs::write(
        extracted.join(format!("{paper}.json")),
        serde_json::to_vec(&doc)?,
    )
    .await?;
    let ids = PassageRepo::new(db.clone())
        .replace_for_paper(
            paper,
            vec![
                NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 2,
                    char_start: 1,
                    char_end: 5,
                    section: None,
                    text: "é\n\n雪".into(),
                    is_reference: false,
                },
                NewPassage {
                    ordinal: 1,
                    page_start: 2,
                    page_end: 2,
                    char_start: 4,
                    char_end: 5,
                    section: None,
                    text: "雪".into(),
                    is_reference: false,
                },
            ],
        )
        .await?;
    let [passage, page_two_passage] = ids.as_slice() else {
        return Err("expected two passages".into());
    };

    let response = app
        .get(&format!("/papers/{paper}?passage={passage}"))
        .await?;
    assert_eq!(response.status, StatusCode::OK);
    let html = response.text()?;
    for expected in [
        "aria-label=\"Main navigation\"".into(),
        "<h1>Cited paper</h1>".into(),
        "Jane Doe, Joe Doe".into(),
        "<span>2020</span>".into(),
        "href=\"https://doi.org/10.1234/sample%23section\" target=\"_blank\" rel=\"noopener noreferrer\"".into(),
        "href=\"https://arxiv.org/abs/2001.01234\" target=\"_blank\" rel=\"noopener noreferrer\"".into(),
        ">Ready</span>".into(),
        "aria-label=\"On this paper\"".into(),
        "href=\"#paper-abstract\"".into(),
        "href=\"#paper-references\"".into(),
        "href=\"#paper-text\"".into(),
        "Example &lt;em&gt;abstract&lt;/em&gt;".into(),
        format!("href=\"/topics/{topic}/library\">Physics</a>"),
        format!("href=\"/papers/{cited}\">Doe et al. &lt;reference&gt;</a>"),
        "Unmatched &lt;reference&gt;".into(),
        format!("href=\"/files/{paper}.pdf\""),
        format!("href=\"/files/{paper}.pdf#page=1\""),
        "<h3>Page 2</h3>".into(),
        "<mark id=\"selected-passage\">é</mark>".into(),
        "<mark>雪</mark>".into(),
        "&lt;em&gt;text&lt;/em&gt;".into(),
    ] {
        assert!(html.contains(&expected), "missing {expected}: {html}");
    }
    assert!(!html.contains("Unmatched &lt;reference&gt;</a>"), "{html}");

    let response = app
        .get(&format!("/papers/{paper}?passage={page_two_passage}"))
        .await?;
    let html = response.text()?;
    assert!(
        html.contains("<mark id=\"selected-passage\">雪</mark>"),
        "{html}"
    );
    assert!(
        html.contains(&format!("href=\"/files/{paper}.pdf#page=2\"")),
        "{html}"
    );
    assert_eq!(html.matches("<mark").count(), 1, "{html}");

    let response = app.get(&format!("/papers/{paper}")).await?;
    let html = response.text()?;
    assert!(html.contains("<h3>Page 2</h3>"), "{html}");
    assert!(!html.contains("<mark"), "{html}");
    assert!(!html.contains("#page="), "{html}");

    let response = app.get(&format!("/papers/{paper}?passage=9000")).await?;
    let html = response.text()?;
    assert!(
        html.contains("The requested passage was not found."),
        "{html}"
    );
    assert!(
        html.contains("View paper without the passage selection"),
        "{html}"
    );
    assert!(!html.contains("<mark"), "{html}");

    let response = app.get(&format!("/papers/{paper}?passage=invalid")).await?;
    let html = response.text()?;
    assert!(html.contains("Use a valid passage ID."), "{html}");
    assert!(!html.contains("<mark"), "{html}");
    Ok(())
}

#[tokio::test]
async fn renders_upload_guidance_for_metadata_only_and_the_missing_paper_view() -> TestResult {
    let app = TestApp::builder().build()?;
    let db = &app.state.db;
    let paper = PaperRepo::new(db.clone())
        .insert(NewPaper::new(
            "Bibliographic entry",
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        ))
        .await?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Reading list")?, None).await?;
    topics.add_paper(topic, paper).await?;

    let response = app.get(&format!("/papers/{paper}")).await?;
    let html = response.text()?;
    assert!(html.contains(">Metadata only</span>"), "{html}");
    assert!(
        html.contains("This paper has no extracted text yet."),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "href=\"/topics/{topic}/library\">Upload a PDF in Reading list</a>"
        )),
        "{html}",
    );
    assert!(!html.contains("Open PDF"), "{html}");

    let response = app.get("/papers/9000").await?;
    let html = response.text()?;
    assert!(html.contains("<h1>Paper not found</h1>"), "{html}");
    assert!(html.contains("Back to topics"), "{html}");
    Ok(())
}
