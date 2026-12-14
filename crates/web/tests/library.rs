//! Offline HTTP workflows for the paper library.
#![cfg(feature = "ssr")]

mod support;

use std::{io, sync::Arc, time::Duration};

use axum::http::StatusCode;
use domain::{
    dto::{ImportResult, PaperDetail, PaperStatusEvent, PaperSummary, TopicSummary, UploadResult},
    enums::{JobStage, JobStatus, PaperStatus},
    error::AppError,
    ids::{PaperId, TopicId},
};
use llm::stub::StubLanguageModel;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{
    files::FileStore,
    jobs::{Job, JobRepo},
    papers::PaperRepo,
};
use support::{TestApp, TestResult, fixtures_dir, multipart};
use tokio::{fs, sync::broadcast, time::timeout};

#[tokio::test]
async fn creates_renames_and_deletes_a_topic_with_a_unique_name() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = create_topic(&app, "  Transformers  ").await?;
    let topics: Vec<TopicSummary> = call(&app, "list_topics", json!({})).await?;
    assert!(matches!(topics.as_slice(), [topic]
        if topic.id == topic_id && topic.name.as_str() == "Transformers" && topic.paper_count == 0));

    let duplicate = app
        .post_json("/api/create_topic", &json!({"name": "transformers"}))
        .await?;
    assert!(!duplicate.status.is_success());
    let error = duplicate.json::<AppError>()?;
    assert!(
        matches!(&error, AppError::Validation { field, .. } if field == "name"),
        "{error:?}"
    );

    call::<()>(
        &app,
        "update_topic",
        json!({"id": topic_id, "name": "Transformer Models"}),
    )
    .await?;
    let topics: Vec<TopicSummary> = call(&app, "list_topics", json!({})).await?;
    assert!(matches!(topics.as_slice(), [topic]
        if topic.id == topic_id && topic.name.as_str() == "Transformer Models"));

    let paper_id = upload_pdf(&app, topic_id).await?;
    call::<()>(&app, "delete_topic", json!({"id": topic_id})).await?;
    let topics: Vec<TopicSummary> = call(&app, "list_topics", json!({})).await?;
    assert!(topics.is_empty());
    let paper = get_paper(&app, paper_id).await?;
    assert!(paper.topics.is_empty());
    assert!(paper.has_pdf);
    Ok(())
}

#[tokio::test]
async fn replaces_the_provisional_upload_title_when_the_paper_is_ready() -> TestResult {
    let title = "PAGE ONE ALPHA introduces the synthetic study.";
    for legacy in [false, true] {
        let app = TestApp::builder()
            .stub_model(StubLanguageModel::new().with_json(json!({
                "title": title, "authors": [], "year": null, "abstract": null,
            })))
            .build()?;
        let topic_id = create_topic(&app, "Uploads").await?;
        let paper_id = upload_pdf(&app, topic_id).await?;
        if legacy {
            app.state
                .db
                .call(move |db| {
                    db.execute(
                        "UPDATE paper SET metadata_source = 'pdf' WHERE id = ?1",
                        [paper_id.get()],
                    )?;
                    Ok(())
                })
                .await?;
        }
        let queued = get_paper(&app, paper_id).await?;
        assert_eq!(queued.summary.status, PaperStatus::Processing);
        assert_eq!(queued.summary.stage, Some(JobStage::Extract));
        assert_eq!(queued.summary.title, "fixture");

        let ready = run_to_ready(app, paper_id).await?;
        assert!(ready.has_pdf);
        assert_eq!(ready.page_count, Some(3));
        assert_eq!(ready.summary.title, title);
    }
    Ok(())
}

#[tokio::test]
async fn upload_uses_the_printed_title_without_a_model_key() -> TestResult {
    let app = TestApp::builder().openai_key_configured(false).build()?;
    let topic_id = create_topic(&app, "Local uploads").await?;
    let pdf = fs::read(fixtures_dir().join("pdf/generated/paper-title.pdf")).await?;
    let UploadResult::Accepted { paper_id } =
        upload(&app, topic_id, "archived-copy.pdf", &pdf).await?
    else {
        return Err("expected an accepted upload".into());
    };
    let ready = run_to_ready(app, paper_id).await?;
    assert_eq!(ready.summary.title, "Learning from Small Data");
    Ok(())
}

#[tokio::test]
async fn duplicate_upload_requires_confirmation_to_add_an_existing_paper() -> TestResult {
    let app = TestApp::builder().build()?;
    let first = create_topic(&app, "Originals").await?;
    let second = create_topic(&app, "Related papers").await?;
    let paper_id = upload_pdf(&app, first).await?;
    let pdf = fixture_pdf().await?;

    for topic_id in [first, second] {
        let result = upload(&app, topic_id, "renamed.pdf", &pdf).await?;
        assert_eq!(result, UploadResult::Duplicate { existing: paper_id });
    }
    assert!(list_papers(&app, second).await?.is_empty());
    call::<()>(
        &app,
        "add_paper_to_topic",
        json!({"topic_id": second, "paper_id": paper_id}),
    )
    .await?;
    for topic_id in [first, second] {
        let papers = list_papers(&app, topic_id).await?;
        assert!(matches!(papers.as_slice(), [paper] if paper.id == paper_id));
    }
    assert_eq!(JobRepo::new(app.state.db.clone()).active_count().await?, 1);
    Ok(())
}

#[tokio::test]
async fn duplicate_identifier_requires_confirmation_to_add_an_existing_paper() -> TestResult {
    let app = TestApp::builder().build()?;
    let first = create_topic(&app, "Original imports").await?;
    let second = create_topic(&app, "Related imports").await?;
    let ImportResult::Accepted { paper_id, .. } =
        import(&app, first, "10.18653/v1/N19-1423").await?
    else {
        return Err("expected an accepted DOI import".into());
    };

    for topic_id in [first, second] {
        let result = import(&app, topic_id, "https://doi.org/10.18653/v1/N19-1423").await?;
        assert_eq!(result, ImportResult::Duplicate { existing: paper_id });
    }
    assert!(list_papers(&app, second).await?.is_empty());
    call::<()>(
        &app,
        "add_paper_to_topic",
        json!({"topic_id": second, "paper_id": paper_id}),
    )
    .await?;
    for topic_id in [first, second] {
        let papers = list_papers(&app, topic_id).await?;
        assert!(matches!(papers.as_slice(), [paper] if paper.id == paper_id));
    }
    assert_eq!(JobRepo::new(app.state.db.clone()).active_count().await?, 0);
    Ok(())
}

#[tokio::test]
async fn rejects_plain_text_renamed_to_pdf() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = create_topic(&app, "Uploads").await?;

    let result = upload(&app, topic_id, "notes.pdf", b"These are plain-text notes.").await?;

    assert_eq!(
        result,
        UploadResult::Rejected {
            reason: "This file isn't a PDF.".into()
        }
    );
    assert!(list_papers(&app, topic_id).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn rejects_oversized_upload_with_the_configured_limit() -> TestResult {
    let app = TestApp::builder()
        .settings(|settings| settings.ingest.max_file_mb = 1)
        .build()?;
    let topic_id = create_topic(&app, "Uploads").await?;
    let mut pdf = fixture_pdf().await?;
    pdf.resize(1_000_001, b' ');

    let result = upload(&app, topic_id, "oversized.pdf", &pdf).await?;

    assert_eq!(
        result,
        UploadResult::Rejected {
            reason: "This file is larger than 1 MB.".into()
        }
    );
    assert!(list_papers(&app, topic_id).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn arxiv_import_goes_from_queued_to_ready_with_scholarly_metadata() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = create_topic(&app, "Imports").await?;
    let result = import(&app, topic_id, "1706.03762").await?;
    let ImportResult::Accepted { paper_id, status } = result else {
        return Err(format!("expected an accepted arXiv import, got {result:?}").into());
    };
    assert_eq!(status, PaperStatus::Processing);
    let queued = JobRepo::new(app.state.db.clone())
        .for_paper(paper_id)
        .await?;
    assert!(matches!(queued.as_slice(), [job]
        if job.stage == JobStage::Extract && job.status == JobStatus::Queued));

    let ready = run_to_ready(app, paper_id).await?;
    assert_eq!(ready.arxiv_id.as_deref(), Some("1706.03762"));
    assert_eq!(ready.summary.title, "Attention Is All You Need");
    assert_eq!(ready.summary.year, Some(2017));
    assert_eq!(
        ready.summary.authors.first().map(String::as_str),
        Some("Ashish Vaswani")
    );
    assert!(ready.has_pdf);
    Ok(())
}

#[tokio::test]
async fn doi_without_an_open_pdf_imports_as_metadata_only() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = create_topic(&app, "Imports").await?;
    let result = import(&app, topic_id, "10.18653/v1/N19-1423").await?;
    let ImportResult::Accepted { paper_id, status } = result else {
        return Err(format!("expected an accepted DOI import, got {result:?}").into());
    };
    assert_eq!(status, PaperStatus::MetadataOnly);

    let detail = get_paper(&app, paper_id).await?;
    assert_eq!(detail.doi.as_deref(), Some("10.18653/v1/n19-1423"));
    assert_eq!(
        detail.summary.title,
        "BERT: Pre-training of Deep Bidirectional Transformers for Language Understanding"
    );
    assert_eq!(detail.summary.status, PaperStatus::MetadataOnly);
    assert_eq!(detail.summary.year, Some(2019));
    assert_eq!(detail.summary.stage, None);
    assert!(!detail.has_pdf);
    assert_eq!(list_papers(&app, topic_id).await?, [detail.summary]);
    assert!(
        JobRepo::new(app.state.db.clone())
            .for_paper(paper_id)
            .await?
            .is_empty()
    );
    Ok(())
}

#[tokio::test]
async fn user_edited_title_survives_retry_and_automatic_metadata_extraction() -> TestResult {
    let app = TestApp::builder()
        .stub_model(StubLanguageModel::new().with_json(json!({
            "title": "PAGE ONE ALPHA introduces the synthetic study.",
            "authors": [],
            "year": 2021,
            "abstract": null,
        })))
        .build()?;
    let topic_id = create_topic(&app, "Corrections").await?;
    let paper_id = upload_pdf(&app, topic_id).await?;
    let title = "My corrected title";
    call::<()>(
        &app,
        "update_paper_metadata",
        json!({"paper_id": paper_id, "title": title}),
    )
    .await?;

    // Seed a failed extraction so retry runs the full ingestion pipeline.
    let jobs = JobRepo::new(app.state.db.clone());
    let job = claim_extract(&jobs, paper_id).await?;
    let reason = "The PDF could not be processed.";
    jobs.fail(job.id, reason).await?;
    drop(jobs);
    PaperRepo::new(app.state.db.clone())
        .set_status(paper_id, PaperStatus::Failed, Some(reason.into()))
        .await?;
    let failed = get_paper(&app, paper_id).await?;
    assert_eq!(failed.summary.status, PaperStatus::Failed);
    assert_eq!(failed.summary.title, title);
    assert_eq!(failed.summary.year, None);
    call::<()>(&app, "retry_paper", json!({"paper_id": paper_id})).await?;
    assert_eq!(
        get_paper(&app, paper_id).await?.summary.status,
        PaperStatus::Processing
    );

    let ready = run_to_ready(app, paper_id).await?;
    assert_eq!(
        ready.summary.year,
        Some(2021),
        "automatic metadata was applied"
    );
    assert_eq!(ready.summary.title, title);
    Ok(())
}

#[tokio::test]
async fn reprocesses_a_ready_paper_and_preserves_the_edited_title() -> TestResult {
    let app = TestApp::builder().build()?.with_runner().await?;
    let topic_id = create_topic(&app, "Reprocessing").await?;
    let mut events = app.state.events.subscribe();
    let paper_id = upload_pdf(&app, topic_id).await?;
    wait_for_ready(&app, &mut events, paper_id).await?;
    let title = "My corrected title";
    call::<()>(
        &app,
        "update_paper_metadata",
        json!({"paper_id": paper_id, "title": title}),
    )
    .await?;

    call::<()>(&app, "reprocess_paper", json!({"paper_id": paper_id})).await?;
    let ready = wait_for_ready(&app, &mut events, paper_id).await?;

    assert_eq!(ready.summary.title, title);
    let jobs = JobRepo::new(app.state.db.clone())
        .for_paper(paper_id)
        .await?;
    assert_eq!(
        jobs.iter()
            .filter(|job| job.stage == JobStage::Extract && job.status == JobStatus::Done)
            .count(),
        2,
    );
    Ok(())
}

#[tokio::test]
async fn interrupted_ingestion_is_reported_as_failed_after_restart() -> TestResult {
    let data_dir = Arc::new(tempfile::tempdir()?);
    let app = TestApp::builder().build_in(Arc::clone(&data_dir))?;
    let topic_id = create_topic(&app, "Interrupted uploads").await?;
    let paper_id = upload_pdf(&app, topic_id).await?;
    let job = claim_extract(&JobRepo::new(app.state.db.clone()), paper_id).await?;
    assert_eq!(
        get_paper(&app, paper_id).await?.summary.status,
        PaperStatus::Processing
    );
    drop(app);

    let restarted = TestApp::builder().build_in(data_dir)?.with_runner().await?;
    let detail = get_paper(&restarted, paper_id).await?;

    assert_eq!(detail.summary.status, PaperStatus::Failed);
    assert_eq!(detail.summary.stage, Some(JobStage::Extract));
    assert_eq!(
        detail.summary.failure_reason.as_deref(),
        Some("Processing was interrupted. Retry to continue.")
    );
    let jobs = JobRepo::new(restarted.state.db.clone())
        .for_paper(paper_id)
        .await?;
    assert!(
        matches!(jobs.as_slice(), [failed] if failed.id == job.id && failed.status == JobStatus::Failed)
    );
    Ok(())
}

#[tokio::test]
async fn deletes_the_paper_and_its_stored_pdf() -> TestResult {
    let app = TestApp::builder().build()?;
    let topic_id = create_topic(&app, "Uploads").await?;
    let paper_id = upload_pdf(&app, topic_id).await?;
    let files = FileStore::new(app.state.db.clone(), app.state.data_dir.join("files"));
    let path = files
        .path_for(paper_id)
        .await?
        .ok_or_else(|| io::Error::other("uploaded PDF has no stored path"))?;
    assert!(fs::try_exists(&path).await?);
    let url = format!("/files/{paper_id}.pdf");
    assert_eq!(app.get(&url).await?.status, StatusCode::OK);

    call::<()>(&app, "delete_paper", json!({"paper_id": paper_id})).await?;

    assert!(
        !fs::try_exists(&path).await?,
        "PDF still exists at {path:?}"
    );
    assert_eq!(app.get(&url).await?.status, StatusCode::NOT_FOUND);
    assert!(list_papers(&app, topic_id).await?.is_empty());
    Ok(())
}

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

async fn create_topic(app: &TestApp, name: &str) -> TestResult<TopicId> {
    call(app, "create_topic", json!({"name": name})).await
}

async fn get_paper(app: &TestApp, paper_id: PaperId) -> TestResult<PaperDetail> {
    call(app, "get_paper", json!({"paper_id": paper_id})).await
}

async fn list_papers(app: &TestApp, topic_id: TopicId) -> TestResult<Vec<PaperSummary>> {
    call(
        app,
        "list_papers",
        json!({"topic_id": topic_id, "filter": {}}),
    )
    .await
}

async fn import(app: &TestApp, topic_id: TopicId, identifier: &str) -> TestResult<ImportResult> {
    call(
        app,
        "import_identifier",
        json!({"topic_id": topic_id, "identifier": identifier}),
    )
    .await
}

async fn fixture_pdf() -> TestResult<Vec<u8>> {
    Ok(fs::read(fixtures_dir().join("pdf/generated/valid-3pages.pdf")).await?)
}

async fn upload(
    app: &TestApp,
    topic_id: TopicId,
    name: &str,
    bytes: &[u8],
) -> TestResult<UploadResult> {
    let response = app
        .send(multipart(
            "/api/upload",
            Some(("topic_id", topic_id.get())),
            &[(name, bytes)],
        )?)
        .await?;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text()?);
    let results = response.json::<Vec<UploadResult>>()?;
    let [result] = <[UploadResult; 1]>::try_from(results)
        .map_err(|results| format!("expected one upload result, got {results:?}"))?;
    Ok(result)
}

async fn upload_pdf(app: &TestApp, topic_id: TopicId) -> TestResult<PaperId> {
    let result = upload(app, topic_id, "fixture.pdf", &fixture_pdf().await?).await?;
    match result {
        UploadResult::Accepted { paper_id } => Ok(paper_id),
        _ => Err(format!("expected an accepted upload, got {result:?}").into()),
    }
}

async fn claim_extract(jobs: &JobRepo, paper_id: PaperId) -> TestResult<Job> {
    let job = jobs
        .claim_next()
        .await?
        .ok_or_else(|| io::Error::other("no queued upload job"))?;
    assert_eq!(
        (job.paper_id, job.stage, job.status),
        (paper_id, JobStage::Extract, JobStatus::Running)
    );
    Ok(job)
}

async fn run_to_ready(app: TestApp, paper_id: PaperId) -> TestResult<PaperDetail> {
    let mut events = app.state.events.subscribe();
    let app = app.with_runner().await?;
    wait_for_ready(&app, &mut events, paper_id).await
}

async fn wait_for_ready(
    app: &TestApp,
    events: &mut broadcast::Receiver<PaperStatusEvent>,
    paper_id: PaperId,
) -> TestResult<PaperDetail> {
    let terminal = timeout(Duration::from_secs(10), async {
        loop {
            let event = events.recv().await?;
            if event.paper_id == paper_id && event.status != PaperStatus::Processing {
                return TestResult::Ok(event);
            }
        }
    })
    .await??;
    assert_eq!(terminal.status, PaperStatus::Ready, "{terminal:?}");
    let detail = get_paper(app, paper_id).await?;
    assert_eq!(detail.summary.status, PaperStatus::Ready);
    Ok(detail)
}
