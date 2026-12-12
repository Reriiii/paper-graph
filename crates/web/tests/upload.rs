//! Offline multipart tests through the production router and localhost guard.
#![cfg(feature = "ssr")]

mod support;

use std::{fs, io::Write};

use axum::{
    body::{Body, Bytes},
    http::{Request, StatusCode, header},
};
use domain::{
    dto::UploadResult,
    enums::{JobStage, JobStatus, MetadataSource, PaperStatus},
    ids::{PaperId, TopicId},
    values::TopicName,
};
use sha2::{Digest, Sha256};
use store::{
    files::FileStore,
    jobs::JobRepo,
    papers::{NewPaper, PaperRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult, fixtures_dir};
use tower::ServiceExt;

fn multipart(
    path: &str,
    id: Option<(&str, i64)>,
    files: &[(&str, &[u8])],
) -> TestResult<Request<Body>> {
    let mut body = Vec::new();
    for (name, bytes) in files {
        write!(
            body,
            "--BOUNDARY\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )?;
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    if let Some((field, value)) = id {
        write!(
            body,
            "--BOUNDARY\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
        )?;
    }
    body.extend_from_slice(b"--BOUNDARY--\r\n");
    // Yield between frames so the parser cannot buffer the entire batch in one poll.
    let total = body.len();
    let frames = futures::stream::unfold(Bytes::from(body), move |mut bytes| async move {
        if bytes.is_empty() {
            return None;
        }
        if bytes.len() < total {
            tokio::task::yield_now().await;
        }
        let frame = bytes.split_to(bytes.len().min(16_384));
        Some((Ok::<_, std::io::Error>(frame), bytes))
    });
    Ok(Request::post(path)
        .header(
            header::CONTENT_TYPE,
            "multipart/form-data; boundary=BOUNDARY",
        )
        .body(Body::from_stream(frames))?)
}

fn pdf() -> TestResult<Vec<u8>> {
    Ok(fs::read(
        fixtures_dir().join("pdf/generated/valid-3pages.pdf"),
    )?)
}

async fn upload(
    app: &TestApp,
    topic: TopicId,
    files: &[(&str, &[u8])],
) -> TestResult<Vec<UploadResult>> {
    let response = app
        .send(multipart(
            "/api/upload",
            Some(("topic_id", topic.get())),
            files,
        )?)
        .await?;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text()?);
    Ok(response.json()?)
}

fn no_temps(app: &TestApp) -> TestResult {
    assert!(
        fs::read_dir(app.state.data_dir.join("tmp"))?
            .next()
            .is_none()
    );
    Ok(())
}

async fn check_stored(app: &TestApp, id: PaperId, data: &[u8]) -> TestResult {
    let hash = format!("{:x}", Bytes::copy_from_slice(&Sha256::digest(data)));
    let paper = PaperRepo::new(app.state.db.clone()).get(id).await?;
    assert_eq!(paper.status, PaperStatus::Processing);
    assert_eq!(paper.content_hash.as_ref(), Some(&hash));
    let dir = app.state.data_dir.join("files");
    let path = FileStore::new(app.state.db.clone(), dir.clone())
        .path_for(id)
        .await?;
    let expected = dir.join(format!("{hash}.pdf"));
    assert_eq!(path, Some(expected.clone()));
    assert_eq!(fs::read(expected)?, data);
    let jobs = JobRepo::new(app.state.db.clone()).for_paper(id).await?;
    assert!(
        matches!(jobs.as_slice(), [job] if job.stage == JobStage::Extract && job.status == JobStatus::Queued)
    );
    no_temps(app)
}

#[tokio::test]
async fn stores_and_deduplicates_across_topics() -> TestResult {
    let app = TestApp::builder().build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let first = topics.create(TopicName::new("First")?, None).await?;
    let second = topics.create(TopicName::new("Second")?, None).await?;
    let data = pdf()?;
    let results = upload(&app, first, &[("../Research.PDF", &data)]).await?;
    let [UploadResult::Accepted { paper_id: id }] = results.as_slice() else {
        return Err(format!("Unexpected result {results:?}").into());
    };
    let paper = PaperRepo::new(app.state.db.clone()).get(*id).await?;
    assert_eq!(paper.title, "Research");
    for topic in [first, second, second] {
        assert_eq!(
            upload(&app, topic, &[("same.txt", &data)]).await?,
            [UploadResult::Duplicate { existing: *id }]
        );
        assert_eq!(topics.papers_in(topic).await?, [*id]);
    }
    check_stored(&app, *id, &data).await
}

#[tokio::test]
async fn rejects_bad_parts_and_keeps_later_files_at_the_limits() -> TestResult {
    let app = TestApp::builder()
        .settings(|s| s.ingest.max_file_mb = 1)
        .build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let topic = topics.create(TopicName::new("Mixed")?, None).await?;
    let mut oversize = b"%PDF-".to_vec();
    oversize.resize(1_100_000, 0);
    let late = [vec![0; 1020], b"%PDF-".to_vec()].concat();
    let mut valid = [vec![0; 1019], b"%PDF-".to_vec()].concat();
    valid.resize(1_000_000, 0);
    let results = upload(
        &app,
        topic,
        &[
            ("x.pdf", b"plain text"),
            ("empty.pdf", b""),
            ("late.pdf", &late),
            ("big.pdf", &oversize),
            ("ok.txt", &valid),
        ],
    )
    .await?;
    let [a, b, c, large, UploadResult::Accepted { paper_id }] = results.as_slice() else {
        return Err(format!("Unexpected results {results:?}").into());
    };
    for rejected in [a, b, c] {
        assert_eq!(
            rejected,
            &UploadResult::Rejected {
                reason: "This file isn't a PDF.".into()
            }
        );
    }
    assert_eq!(
        large,
        &UploadResult::Rejected {
            reason: "This file is larger than 1 MB.".into()
        }
    );
    assert_eq!(topics.papers_in(topic).await?, [*paper_id]);
    check_stored(&app, *paper_id, &valid).await
}

#[tokio::test]
async fn failed_storage_does_not_reserve_the_hash() -> TestResult {
    let app = TestApp::builder().build()?;
    let topics = TopicRepo::new(app.state.db.clone());
    let topic = topics.create(TopicName::new("Retry")?, None).await?;
    let data = pdf()?;
    let files = [("paper.pdf", data.as_slice())];
    let blocked = app.state.data_dir.join("files");
    fs::write(&blocked, b"unavailable")?;
    let failed = upload(&app, topic, &files).await?;
    assert!(matches!(failed.as_slice(), [UploadResult::Rejected { .. }]));
    assert!(topics.papers_in(topic).await?.is_empty());
    no_temps(&app)?;
    fs::remove_file(blocked)?;
    let retry = upload(&app, topic, &files).await?;
    assert!(matches!(retry.as_slice(), [UploadResult::Accepted { .. }]));
    no_temps(&app)
}

#[tokio::test]
async fn invalid_requests_leave_no_uploads() -> TestResult {
    let app = TestApp::builder().build()?;
    let files = [("upload.pdf", b"%PDF-".as_slice())];
    let request = multipart("/api/upload", Some(("topic_id", 9)), &files)?;
    let Ok(response) = app.router.clone().oneshot(request).await;
    assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST);
    for (id, expected) in [
        (None, StatusCode::BAD_REQUEST),
        (Some(("topic_id", 9)), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            app.send(multipart("/api/upload", id, &files)?)
                .await?
                .status,
            expected
        );
    }
    assert_eq!(JobRepo::new(app.state.db.clone()).active_count().await?, 0);
    no_temps(&app)
}

#[tokio::test]
async fn attaches_once_and_does_not_merge_duplicate_papers() -> TestResult {
    let app = TestApp::builder().build()?;
    let papers = PaperRepo::new(app.state.db.clone());
    let new = || {
        NewPaper::new(
            "Bibliography",
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        )
    };
    let id = papers.insert(new()).await?;
    let other = papers.insert(new()).await?;
    let data = pdf()?;
    let attach = |paper: PaperId| {
        multipart(
            &format!("/api/papers/{paper}/pdf"),
            Some(("paper_id", paper.get())),
            &[("x.pdf", &data)],
        )
    };
    assert_eq!(
        app.send(attach(id)?).await?.json::<UploadResult>()?,
        UploadResult::Accepted { paper_id: id }
    );
    check_stored(&app, id, &data).await?;
    papers.set_status(id, PaperStatus::Ready, None).await?;
    assert_eq!(app.send(attach(id)?).await?.status, StatusCode::CONFLICT);
    assert_eq!(
        app.send(attach(other)?).await?.json::<UploadResult>()?,
        UploadResult::Duplicate { existing: id }
    );
    let unchanged = papers.get(other).await?;
    assert_eq!(unchanged.status, PaperStatus::MetadataOnly);
    assert_eq!(unchanged.content_hash, None);
    no_temps(&app)
}

#[tokio::test]
async fn runner_indexes_uploaded_pdf() -> TestResult {
    let app = TestApp::builder().build()?.with_runner().await?;
    let mut events = app.state.events.subscribe();
    let db = app.state.db.clone();
    let topic = TopicRepo::new(db.clone())
        .create(TopicName::new("Library")?, None)
        .await?;
    let results = upload(&app, topic, &[("valid-3pages.pdf", &pdf()?)]).await?;
    let [UploadResult::Accepted { paper_id }] = results.as_slice() else {
        return Err(format!("Unexpected result {results:?}").into());
    };
    let event = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let event = events.recv().await?;
            if event.status != PaperStatus::Processing {
                return Ok::<_, tokio::sync::broadcast::error::RecvError>(event);
            }
        }
    })
    .await??;
    assert_eq!(event.paper_id, *paper_id);
    assert_eq!(event.status, PaperStatus::Ready, "{event:?}");
    assert_eq!(
        PaperRepo::new(db.clone()).get(*paper_id).await?.status,
        PaperStatus::Ready
    );
    assert!(
        !store::passages::PassageRepo::new(db)
            .for_paper(*paper_id)
            .await?
            .is_empty()
    );
    Ok(())
}
