//! In-process HTTP tests for serving original PDFs.

#![cfg(feature = "ssr")]

mod support;

use axum::http::{Request, StatusCode, header};
use domain::{
    enums::{MetadataSource, PaperStatus},
    ids::PaperId,
};
use store::{
    files::FileStore,
    papers::{NewPaper, PaperRepo},
};
use support::{TestApp, TestResponse, TestResult};

const PDF: &[u8] = include_bytes!("../../../fixtures/pdf/encrypted.pdf");
const PDF_SHA256: &str = "90be369abadbdb9f1b81afbba6527d98244091f46431499ef937ccd02f5a2ff1";
const PDF_DISPOSITION: &str = "inline; filename=\"Paper.pdf\"; filename*=UTF-8''Paper.pdf";

async fn insert_paper(app: &TestApp, status: PaperStatus) -> TestResult<PaperId> {
    let papers = PaperRepo::new(app.state.db.clone());
    Ok(papers
        .insert(NewPaper::new("Paper", status, MetadataSource::Pdf))
        .await?)
}

async fn store_pdf(app: &TestApp, paper: PaperId, original_name: &str) -> TestResult {
    let temp = app.state.data_dir.join("staged.pdf");
    tokio::fs::write(&temp, PDF).await?;
    let files = FileStore::new(app.state.db.clone(), app.state.data_dir.join("files"));
    files
        .store_file(paper, &temp, PDF_SHA256, original_name, PDF.len() as u64)
        .await?;
    Ok(())
}

fn assert_pdf_headers(response: &TestResponse, disposition: &str) {
    let headers = &response.headers;
    assert_eq!(headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(headers[header::CONTENT_DISPOSITION], disposition);
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::CACHE_CONTROL], "private, max-age=0");
    assert_eq!(
        headers[header::CONTENT_SECURITY_POLICY],
        "default-src 'none'; object-src 'self'"
    );
}

fn assert_not_found(response: &TestResponse, path: &str) {
    assert_eq!(response.status, StatusCode::NOT_FOUND, "{path}");
    assert_eq!(
        response.headers[header::CONTENT_TYPE],
        "text/plain; charset=utf-8",
        "{path}"
    );
    assert_eq!(&response.body[..], b"PDF not found", "{path}");
}

#[tokio::test]
async fn serves_the_original_pdf_inline() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;

    let response = app.get(&format!("/files/{paper}.pdf")).await?;

    assert_eq!(response.status, StatusCode::OK);
    assert_pdf_headers(&response, PDF_DISPOSITION);
    assert_eq!(response.body.as_ref(), PDF);
    Ok(())
}

#[tokio::test]
async fn serves_pdf_byte_ranges() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;

    let request = Request::get(format!("/files/{paper}.pdf"))
        .header(header::RANGE, "bytes=0-4")
        .body("")?;
    let response = app.send(request).await?;

    assert_eq!(response.status, StatusCode::PARTIAL_CONTENT);
    assert_pdf_headers(&response, PDF_DISPOSITION);
    assert_eq!(response.headers[header::ACCEPT_RANGES], "bytes");
    assert_eq!(
        response.headers[header::CONTENT_RANGE],
        format!("bytes 0-4/{}", PDF.len()).as_str()
    );
    assert_eq!(response.body.as_ref(), b"%PDF-");
    Ok(())
}

#[tokio::test]
async fn revalidates_pdfs_with_if_modified_since() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;
    let path = format!("/files/{paper}.pdf");
    let response = app.get(&path).await?;

    let request = Request::get(path)
        .header(
            header::IF_MODIFIED_SINCE,
            &response.headers[header::LAST_MODIFIED],
        )
        .body("")?;
    let response = app.send(request).await?;

    assert_eq!(response.status, StatusCode::NOT_MODIFIED);
    assert_eq!(
        response.headers[header::CACHE_CONTROL],
        "private, max-age=0"
    );
    assert!(response.body.is_empty());
    Ok(())
}

#[tokio::test]
async fn rejects_unknown_and_metadata_only_papers() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::MetadataOnly).await?;

    for path in [
        format!("/files/{paper}.pdf"),
        "/files/9223372036854775807.pdf".to_owned(),
    ] {
        assert_not_found(&app.get(&path).await?, &path);
    }
    Ok(())
}

#[tokio::test]
async fn rejects_malformed_pdf_urls() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;

    for name in [
        format!("{paper}"),
        format!("0{paper}.pdf"),
        format!("+{paper}.pdf"),
        format!("{paper}.pdf.exe"),
        format!("{paper}%2epdf"),
        "0.pdf".to_owned(),
        "-1.pdf".to_owned(),
        "9223372036854775808.pdf".to_owned(),
        "../x.pdf".to_owned(),
        "%2e%2e".to_owned(),
        "%2e%2e%2fx.pdf".to_owned(),
        "%ff.pdf".to_owned(),
        String::new(),
    ] {
        let path = format!("/files/{name}");
        assert_not_found(&app.get(&path).await?, &path);
    }
    Ok(())
}

#[tokio::test]
async fn rejects_a_corrupt_stored_name_even_if_the_target_exists() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;
    tokio::fs::write(app.state.data_dir.join("x.pdf"), PDF).await?;
    app.state
        .db
        .call(move |db| {
            db.pragma_update(None, "ignore_check_constraints", true)?;
            let result = db.execute(
                "UPDATE paper_file SET stored_name = '../x.pdf' WHERE paper_id = ?1",
                [paper.get()],
            );
            db.pragma_update(None, "ignore_check_constraints", false)?;
            result?;
            Ok(())
        })
        .await?;

    let path = format!("/files/{paper}.pdf");
    assert_not_found(&app.get(&path).await?, &path);
    Ok(())
}

#[tokio::test]
async fn rejects_pdfs_missing_on_disk() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Paper.pdf").await?;
    tokio::fs::remove_file(
        app.state
            .data_dir
            .join("files")
            .join(format!("{PDF_SHA256}.pdf")),
    )
    .await?;

    let path = format!("/files/{paper}.pdf");
    assert_not_found(&app.get(&path).await?, &path);
    Ok(())
}

#[tokio::test]
async fn quotes_the_ascii_filename_and_encodes_the_utf8_filename() -> TestResult {
    let app = TestApp::builder().build()?;
    let paper = insert_paper(&app, PaperStatus::Processing).await?;
    store_pdf(&app, paper, "Résumé \"draft\" (50%).pdf").await?;

    let response = app.get(&format!("/files/{paper}.pdf")).await?;

    assert_eq!(response.status, StatusCode::OK);
    assert_pdf_headers(
        &response,
        "inline; filename=\"Rsum draft (50%).pdf\"; filename*=UTF-8''R%C3%A9sum%C3%A9%20draft%20%2850%25%29.pdf",
    );
    Ok(())
}
