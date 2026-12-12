//! Exercises the guarded library endpoints with offline fixtures.
#![cfg(feature = "ssr")]

mod support;

use std::{io, time::Duration};

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use domain::{
    dto::{
        CharRange, ImportResult, PaperDetail, PaperStatusEvent, PaperSummary, PaperText,
        TopicSummary, UploadResult,
    },
    enums::{JobStage, JobStatus, MetadataSource, PaperStatus},
    error::AppError,
    ids::{PaperId, TopicId},
};
use extract::pdf::{BlockKind, ExtractedDocument, ExtractedPage, TextBlock};
use futures::StreamExt;
use ingest::chunk::full_text;
use leptos::{
    prelude::{Owner, provide_context},
    reactive::computed::ScopedFuture,
};
use paper_graph_web::api::library::{create_topic, paper_status_stream};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{
    files::FileStore,
    jobs::JobRepo,
    papers::{MetadataUpdate, NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult, fixtures_dir};
use tokio::{
    fs,
    time::{sleep, timeout},
};

async fn call<T: DeserializeOwned>(app: &TestApp, name: &str, args: Value) -> TestResult<T> {
    let response = app.post_json(&format!("/api/{name}"), &args).await?;
    assert_eq!(
        response.status,
        StatusCode::OK,
        "{name}: {}",
        response.text()?
    );
    Ok(response.json()?)
}

async fn call_error(app: &TestApp, name: &str, args: Value) -> TestResult<AppError> {
    let response = app.post_json(&format!("/api/{name}"), &args).await?;
    assert!(
        !response.status.is_success(),
        "{name}: {}",
        response.text()?
    );
    Ok(response.json()?)
}

async fn topic(app: &TestApp, name: &str) -> TestResult<TopicId> {
    call(app, "create_topic", json!({"name": name})).await
}

async fn paper(app: &TestApp, status: PaperStatus) -> TestResult<PaperId> {
    Ok(PaperRepo::new(app.state.db.clone())
        .insert(NewPaper::new(
            "Original title",
            status,
            MetadataSource::Identifier,
        ))
        .await?)
}

#[tokio::test]
async fn topics_validate_and_apply_patches_atomically() -> TestResult {
    let app = TestApp::builder().build()?;
    assert!(matches!(
        create_topic("No context".into(), None).await,
        Err(AppError::Internal { .. })
    ));
    let initial: Vec<TopicSummary> = call(&app, "list_topics", json!({})).await?;
    assert!(initial.is_empty());
    let id: TopicId = call(
        &app,
        "create_topic",
        json!({"name": "  Ecology  ", "description": "First"}),
    )
    .await?;
    let other = topic(&app, "Physics").await?;
    for name in ["  ".into(), "x".repeat(121), "eCOLOGY".into()] {
        assert!(matches!(
            call_error(&app, "create_topic", json!({"name": name})).await?,
            AppError::Validation { field, .. } if field == "name"
        ));
    }

    let topics = TopicRepo::new(app.state.db.clone());
    let before = topics.get(id).await?;
    assert_eq!(before.summary.name.as_str(), "Ecology");
    assert!(matches!(
        call_error(&app, "update_topic", json!({"id": id, "name":"physics", "description": "Rejected"})).await?,
        AppError::Validation { field, .. } if field == "name"
    ));
    assert!(matches!(
        call_error(&app, "update_topic", json!({"id": id, "similarity_threshold": 1.1})).await?,
        AppError::Validation { field, .. } if field == "similarity_threshold"
    ));
    assert_eq!(topics.get(id).await?, before);

    call::<()>(
        &app,
        "update_topic",
        json!({
            "id": id, "name": "Biology", "description": "Changed", "similarity_threshold": 0.75,
        }),
    )
    .await?;
    let updated = topics.get(id).await?;
    assert_eq!(
        updated
            .description
            .as_ref()
            .map(|description| description.as_str()),
        Some("Changed")
    );
    assert_eq!(updated.similarity_threshold, 0.75);
    let listed: Vec<TopicSummary> = call(&app, "list_topics", json!({})).await?;
    assert_eq!(listed, [updated.summary, topics.get(other).await?.summary]);
    let paper_id = paper(&app, PaperStatus::MetadataOnly).await?;
    topics.add_paper(id, paper_id).await?;
    call::<()>(&app, "delete_topic", json!({"id": id})).await?;
    assert_eq!(
        call_error(&app, "delete_topic", json!({"id": id})).await?,
        AppError::not_found("topic")
    );
    assert_eq!(
        call_error(&app, "list_papers", json!({"topic_id": id, "filter": {}})).await?,
        AppError::not_found("topic")
    );
    let detail: PaperDetail = call(&app, "get_paper", json!({"paper_id": paper_id})).await?;
    assert!(detail.topics.is_empty());
    Ok(())
}

#[tokio::test]
async fn edits_and_filters_papers_and_changes_topic_membership() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = topic(&app, "Library").await?;
    let paper_id = paper(&app, PaperStatus::MetadataOnly).await?;
    let other = paper(&app, PaperStatus::MetadataOnly).await?;
    for id in [paper_id, other] {
        call::<()>(
            &app,
            "add_paper_to_topic",
            json!({"paper_id": id, "topic_id": topic_id}),
        )
        .await?;
    }
    for (field, args) in [
        ("title", json!({"paper_id": paper_id, "title": "  "})),
        ("authors", json!({"paper_id": paper_id, "authors": [" "]})),
        ("year", json!({"paper_id": paper_id, "year": 1700})),
    ] {
        assert!(matches!(
            call_error(&app, "update_paper_metadata", args).await?,
            AppError::Validation { field: actual, .. } if actual == field
        ));
    }
    call::<()>(
        &app,
        "update_paper_metadata",
        json!({
            "paper_id": paper_id,
            "title": "Corrected title", "authors": ["Jos\u{e9} Silva", "An Author"],
            "year": 2020, "abstract": "Searchable abstract",
        }),
    )
    .await?;
    let papers = PaperRepo::new(app.state.db.clone());
    let stored = papers.get(paper_id).await?;
    assert_eq!(
        stored
            .user_edited_fields
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["abstract", "authors", "title", "year"]
    );
    papers
        .apply_metadata(
            paper_id,
            MetadataUpdate {
                title: Some("Automatic update".into()),
                ..Default::default()
            },
            MetadataSource::Identifier,
        )
        .await?;

    let listed: Vec<PaperSummary> = call(&app, "list_papers", json!({
        "topic_id": topic_id, "filter": {
            "status": "metadata_only", "author": "jose", "year_range": [2019, 2021], "text": "SEARCHABLE",
        },
    })).await?;
    let detail: PaperDetail = call(&app, "get_paper", json!({"paper_id": paper_id})).await?;
    assert_eq!(detail.summary.title, "Corrected title");
    assert_eq!(detail.summary.authors, ["Jos\u{e9} Silva", "An Author"]);
    assert_eq!(
        detail.summary.abstract_text.as_deref(),
        Some("Searchable abstract")
    );
    assert_eq!(detail.summary.year, Some(2020));
    assert!(!detail.has_pdf);
    assert_eq!(listed, [detail.summary]);
    assert_eq!(
        detail
            .topics
            .iter()
            .map(|topic| topic.id)
            .collect::<Vec<_>>(),
        [topic_id]
    );

    call::<()>(
        &app,
        "remove_paper_from_topic",
        json!({"paper_id": paper_id, "topic_id": topic_id}),
    )
    .await?;
    let listed: Vec<PaperSummary> = call(
        &app,
        "list_papers",
        json!({"topic_id": topic_id, "filter": {}}),
    )
    .await?;
    assert_eq!(
        listed.iter().map(|paper| paper.id).collect::<Vec<_>>(),
        [other]
    );
    assert_eq!(papers.get(paper_id).await?, stored);
    let text: PaperText = call(&app, "get_paper_text", json!({"paper_id": paper_id})).await?;
    assert!(text.pages.is_empty());
    assert_eq!(text.highlight, None);
    Ok(())
}

#[tokio::test]
async fn retries_only_failed_papers_and_handles_missing_jobs() -> TestResult {
    let app = TestApp::builder().build()?;
    let papers = PaperRepo::new(app.state.db.clone());
    let jobs = JobRepo::new(app.state.db.clone());
    for stage in [Some(JobStage::Chunk), None] {
        let paper_id = paper(&app, PaperStatus::Processing).await?;
        let failed_job = if let Some(stage) = stage {
            let job = jobs.enqueue(paper_id, stage).await?;
            let claimed = jobs.claim_next().await?;
            assert_eq!(claimed.as_ref().map(|running| running.id), Some(job));
            jobs.fail(job, "fixture failure").await?;
            Some(job)
        } else {
            None
        };
        papers
            .set_status(
                paper_id,
                PaperStatus::Failed,
                Some("fixture failure".into()),
            )
            .await?;
        let detail: PaperDetail = call(&app, "get_paper", json!({"paper_id": paper_id})).await?;
        assert_eq!(detail.summary.stage, stage);
        assert_eq!(
            detail.summary.failure_reason.as_deref(),
            Some("fixture failure")
        );

        let args = json!({"paper_id": paper_id});
        call::<()>(&app, "retry_paper", args.clone()).await?;
        timeout(Duration::from_secs(1), app.state.jobs_wake.notified()).await?;
        let detail: PaperDetail = call(&app, "get_paper", args.clone()).await?;
        assert_eq!(detail.summary.status, PaperStatus::Processing);
        let expected_stage = stage.unwrap_or(JobStage::Extract);
        assert_eq!(detail.summary.stage, Some(expected_stage));
        assert_eq!(detail.summary.failure_reason, None);
        let queued = jobs.for_paper(paper_id).await?;
        assert!(matches!(queued.as_slice(), [job]
            if job.stage == expected_stage && job.status == JobStatus::Queued
                && failed_job.is_none_or(|id| id == job.id)
        ));
        assert!(matches!(
            call_error(&app, "retry_paper", args).await?,
            AppError::Validation { field, .. } if field == "status"
        ));
    }
    Ok(())
}

#[tokio::test]
async fn imports_arxiv_and_processes_the_fixture() -> TestResult {
    let app = TestApp::builder().build()?.with_runner().await?;
    let topic_id = topic(&app, "Imports").await?;
    let import = |identifier: &str| json!({"topic_id": topic_id, "identifier": identifier});
    assert!(matches!(
        call_error(&app, "import_identifier", import("invalid")).await?,
        AppError::Validation { field, .. } if field == "identifier"
    ));
    assert_eq!(
        call_error(
            &app,
            "import_identifier",
            import("10.9999/paper-graph-does-not-exist")
        )
        .await?,
        AppError::not_found("paper")
    );
    let result = call(
        &app,
        "import_identifier",
        import("https://arxiv.org/abs/1706.03762v7"),
    )
    .await?;
    let ImportResult::Accepted {
        paper_id,
        status: PaperStatus::Processing,
    } = result
    else {
        return Err(format!("unexpected arXiv import result: {result:?}").into());
    };
    assert_eq!(
        call::<ImportResult>(&app, "import_identifier", import("1706.03762")).await?,
        ImportResult::Duplicate { existing: paper_id }
    );
    let papers = PaperRepo::new(app.state.db.clone());
    timeout(Duration::from_secs(10), async {
        loop {
            let record = papers.get(paper_id).await?;
            match record.status {
                PaperStatus::Ready => return TestResult::Ok(()),
                PaperStatus::Processing => sleep(Duration::from_millis(20)).await,
                status => {
                    return Err(io::Error::other(format!(
                        "unexpected import status {status:?}: {:?}",
                        record.failure_reason
                    ))
                    .into());
                }
            }
        }
    })
    .await??;
    let detail: PaperDetail = call(&app, "get_paper", json!({"paper_id": paper_id})).await?;
    assert_eq!(detail.arxiv_id.as_deref(), Some("1706.03762"));
    assert_eq!(detail.page_count, Some(3));
    assert!(detail.has_pdf);
    Ok(())
}

#[tokio::test]
async fn highlights_unicode_across_pages_and_deletes_paper_artifacts() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = topic(&app, "Viewer").await?;
    let paper_id = upload(&app, topic_id).await?;
    let files = FileStore::new(app.state.db.clone(), app.state.data_dir.join("files"));
    let pdf = files
        .path_for(paper_id)
        .await?
        .ok_or_else(|| io::Error::other("missing fixture PDF"))?;
    let dir = app.state.data_dir.join("extracted");
    fs::create_dir(&dir).await?;
    let cache = dir.join(format!("{paper_id}.json"));
    let blocks = |texts: &[&str]| {
        texts
            .iter()
            .map(|text| TextBlock {
                text: (*text).into(),
                kind: BlockKind::Body,
            })
            .collect()
    };
    let doc = ExtractedDocument {
        info: Default::default(),
        page_count: 3,
        pages: vec![
            ExtractedPage {
                number: 1,
                blocks: blocks(&["\u{e9}lan", "key"]),
            },
            ExtractedPage {
                number: 2,
                blocks: Vec::new(),
            },
            ExtractedPage {
                number: 3,
                blocks: blocks(&["\u{96ea} ends"]),
            },
        ],
        reference_start: None,
    };
    fs::write(&cache, serde_json::to_vec(&doc)?).await?;
    let passages = PassageRepo::new(app.state.db.clone());
    let ids = passages
        .replace_for_paper(
            paper_id,
            vec![NewPassage {
                ordinal: 0,
                page_start: 1,
                page_end: 3,
                char_start: 6,
                char_end: 12,
                section: None,
                text: "key\n\n\u{96ea}".into(),
                is_reference: false,
            }],
        )
        .await?;
    let [passage_id] = ids.as_slice() else {
        return Err(io::Error::other("expected one stored passage").into());
    };
    let text: PaperText = call(
        &app,
        "get_paper_text",
        json!({
            "paper_id": paper_id, "around_passage": passage_id,
        }),
    )
    .await?;
    assert_eq!(text.highlight, Some(CharRange { start: 6, end: 12 }));
    let mut reconstructed = String::new();
    for page in &text.pages {
        let gap = page.char_start - reconstructed.chars().count();
        reconstructed.push_str(&"\n".repeat(gap));
        reconstructed.push_str(&page.text);
    }
    assert_eq!(reconstructed, full_text(&doc));
    assert_eq!(
        reconstructed.chars().skip(6).take(6).collect::<String>(),
        "key\n\n\u{96ea}"
    );
    assert_eq!(
        text.pages.iter().map(|page| page.page).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let other = paper(&app, PaperStatus::MetadataOnly).await?;
    assert_eq!(
        call_error(
            &app,
            "get_paper_text",
            json!({
                "paper_id": other, "around_passage": passage_id,
            })
        )
        .await?,
        AppError::not_found("passage")
    );

    assert!(pdf.is_file() && cache.is_file());
    call::<()>(&app, "delete_paper", json!({"paper_id": paper_id})).await?;
    assert!(!pdf.exists() && !cache.exists());
    assert!(passages.get(*passage_id).await.is_err());
    assert_eq!(
        call_error(&app, "get_paper", json!({"paper_id": paper_id})).await?,
        AppError::not_found("paper")
    );
    assert_eq!(
        call_error(&app, "delete_paper", json!({"paper_id": paper_id})).await?,
        AppError::not_found("paper")
    );
    Ok(())
}

#[tokio::test]
async fn status_subscription_skips_lagged_and_out_of_topic_events() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = topic(&app, "Watched").await?;
    let outside_id = paper(&app, PaperStatus::MetadataOnly).await?;
    // Exercise the SSR subscription directly because TestApp's in-process requests
    // have no transport socket for an HTTP upgrade.
    let owner = Owner::new();
    let mut events = owner
        .with(|| {
            provide_context(app.state.clone());
            ScopedFuture::new(paper_status_stream(topic_id))
        })
        .await?;
    let outsider = PaperStatusEvent {
        paper_id: outside_id,
        status: PaperStatus::Processing,
        stage: JobStage::Extract,
        failure_reason: None,
    };
    for _ in 0..512 {
        app.state.events.send(outsider.clone())?;
    }
    let paper_id = upload(&app, topic_id).await?;
    let app = app.with_runner().await?;
    timeout(Duration::from_secs(10), async {
        while let Some(event) = events.next().await {
            let event = event?;
            assert_eq!(event.paper_id, paper_id);
            if event.status == PaperStatus::Ready {
                return TestResult::Ok(());
            }
        }
        Err(io::Error::other("subscription ended before the ready event").into())
    })
    .await??;
    drop(events);
    assert_eq!(app.state.events.receiver_count(), 0);
    Ok(())
}

async fn upload(app: &TestApp, topic_id: TopicId) -> TestResult<PaperId> {
    let fixture = fs::read(fixtures_dir().join("pdf/generated/valid-3pages.pdf")).await?;
    let mut form = format!(
        "--BOUNDARY\r\nContent-Disposition: form-data; name=\"topic_id\"\r\n\r\n{topic_id}\r\n\
         --BOUNDARY\r\nContent-Disposition: form-data; name=\"file\"; filename=\"fixture.pdf\"\r\n\
         Content-Type: application/pdf\r\n\r\n"
    )
    .into_bytes();
    form.extend_from_slice(&fixture);
    form.extend_from_slice(b"\r\n--BOUNDARY--\r\n");
    let response = app
        .send(
            Request::post("/api/upload")
                .header(
                    header::CONTENT_TYPE,
                    "multipart/form-data; boundary=BOUNDARY",
                )
                .body(Body::from(form))?,
        )
        .await?;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text()?);
    match response.json::<Vec<UploadResult>>()?.as_slice() {
        [UploadResult::Accepted { paper_id }] => Ok(*paper_id),
        results => Err(format!("unexpected upload result: {results:?}").into()),
    }
}
