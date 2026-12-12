#![cfg(feature = "ssr")]
#![forbid(unsafe_code)]

use extract::{
    pdf::{ExtractError, Limits},
    subprocess::{ChildCommand, extract_isolated},
};
use std::{path::Path, time::Duration};

#[tokio::test]
async fn server_extracts_pages_and_honors_limits() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf/generated/valid-3pages.pdf");
    let command = || ChildCommand {
        program: env!("CARGO_BIN_EXE_paper-graph").into(),
        leading_args: vec!["extract".into()],
    };
    let timeout = Duration::from_secs(10);
    let mut limits = Limits::default();
    let doc = extract_isolated(command(), &path, &limits, timeout)
        .await
        .unwrap();
    assert_eq!(doc.pages.len(), 3);
    limits.max_pages = 2;
    assert_eq!(
        extract_isolated(command(), &path, &limits, timeout).await,
        Err(ExtractError::TooManyPages { pages: 3, limit: 2 })
    );
}
