//! Offline coverage of the extraction API using the workspace's PDF fixtures.
//!
//! The subprocess deadline and child cleanup are exercised by `tests/subprocess.rs`.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};

use extract::pdf::{
    BlockKind, ExtractError, ExtractedDocument, Limits, extract_pdf, extract_pdf_window,
};
use extract::references::extract_references;

const FIXTURE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pdf");

#[test]
fn page_window_matches_original_blocks_and_clips_the_last_page() -> Result<(), ExtractError> {
    let path = generated_fixture("valid-3pages.pdf");
    let limits = Limits::default();
    let full = extract_pdf(&path, &limits)?;
    let window = extract_pdf_window(&path, &limits, None, 2..=4)?;
    assert_eq!(window.page_count, full.page_count);
    assert_eq!(
        window.pages,
        full.pages.into_iter().skip(1).collect::<Vec<_>>()
    );
    assert_eq!(
        extract_pdf_window(&path, &limits, None, 4..=4),
        Err(ExtractError::InvalidPageWindow)
    );
    assert_eq!(
        extract_pdf_window(&path, &limits, None, 1..=9),
        Err(ExtractError::InvalidPageWindow)
    );
    Ok(())
}

#[test]
fn sparse_window_is_reported_even_when_the_full_pdf_is_unindexable() -> Result<(), ExtractError> {
    let path = generated_fixture("no-text-layer.pdf");
    let limits = Limits::default();
    assert_eq!(extract_pdf(&path, &limits), Err(ExtractError::NoText));
    let window = extract_pdf_window(&path, &limits, None, 1..=1)?;
    assert_eq!(
        window
            .pages
            .first()
            .map(|page| (page.number, page.is_sparse())),
        Some((1, true))
    );
    Ok(())
}

#[test]
fn page_export_keeps_source_number_in_manifest() -> Result<(), ExtractError> {
    let path = generated_fixture("valid-3pages.pdf");
    let limits = Limits::default();
    let (manifest, bytes) = extract::visual::export_visual_page(&path, 2, &limits)?;
    assert_eq!(manifest.source_page, 2);
    let pdf = pdf_oxide::PdfDocument::from_bytes(bytes).map_err(|_| ExtractError::Malformed)?;
    assert_eq!(pdf.page_count().ok(), Some(1));
    assert!(
        pdf.extract_text(0)
            .is_ok_and(|text| text.contains("PAGE TWO BETA"))
    );
    Ok(())
}

fn generated_fixture(name: &str) -> PathBuf {
    let path = Path::new(FIXTURE_ROOT).join("generated").join(name);
    assert!(
        path.is_file(),
        "Missing PDF fixture {name}. Run `cargo xtask fixtures` from the workspace root."
    );
    path
}

#[test]
fn valid_pdf_preserves_numbered_pages_headings_and_references() -> Result<(), ExtractError> {
    let document = extract_pdf(&generated_fixture("valid-3pages.pdf"), &Limits::default())?;

    assert_eq!(document.page_count, 3);
    assert_eq!(document.page_count as usize, document.pages.len());
    let page_numbers: Vec<_> = document.pages.iter().map(|page| page.number).collect();
    assert_eq!(page_numbers, [1, 2, 3]);
    for (number, marker) in [
        (1, "PAGE ONE ALPHA"),
        (2, "PAGE TWO BETA"),
        (3, "PAGE THREE GAMMA"),
    ] {
        let matching_pages: Vec<_> = document
            .pages
            .iter()
            .filter(|page| page.blocks.iter().any(|block| block.text.contains(marker)))
            .map(|page| page.number)
            .collect();
        assert_eq!(matching_pages, [number], "page for {marker}");
    }
    assert!(
        document
            .pages
            .iter()
            .flat_map(|page| &page.blocks)
            .any(|block| block.text == "Introduction"
                && matches!(block.kind, BlockKind::Heading { .. }))
    );
    assert_eq!(
        document.reference_start.as_ref().map(|start| start.page),
        Some(3)
    );

    let references = extract_references(&document);
    let entries: Vec<_> = references
        .iter()
        .map(|entry| {
            (
                entry.raw_text.as_str(),
                entry.doi.as_ref().map(|doi| doi.as_str()),
                entry.arxiv_id.as_ref().map(|id| id.as_str()),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            (
                "[1] Synthetic Alpha. doi:10.99999/synthetic-alpha",
                Some("10.99999/synthetic-alpha"),
                None,
            ),
            (
                "[2] Synthetic Beta. arXiv:9912.99999",
                None,
                Some("9912.99999"),
            ),
        ]
    );
    Ok(())
}

#[test]
fn two_column_pdf_finishes_the_left_column_before_the_right()
-> Result<(), Box<dyn std::error::Error>> {
    let document = extract_pdf(&generated_fixture("two-column.pdf"), &Limits::default())?;

    let [page] = document.pages.as_slice() else {
        return Err(format!("expected one page, got {}", document.pages.len()).into());
    };
    let text = page
        .blocks
        .iter()
        .map(|block| block.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let (left, right) = text
        .split_once("RIGHT COLUMN SECOND")
        .ok_or("missing right-column marker")?;

    for line in [
        "LEFT COLUMN FIRST",
        "Alpha starts the left column.",
        "Beta follows in the left column.",
        "Gamma ends the left column.",
    ] {
        assert!(
            left.contains(line),
            "expected {line:?} before the right column in {text:?}"
        );
    }
    for line in [
        "Delta starts the right column.",
        "Epsilon follows in the right column.",
        "Zeta ends the right column.",
    ] {
        assert!(
            right.contains(line),
            "expected {line:?} in the right column in {text:?}"
        );
    }
    Ok(())
}

#[test]
fn unreadable_pdfs_return_the_matching_error() {
    for (path, expected) in [
        (generated_fixture("malformed.pdf"), ExtractError::Malformed),
        (generated_fixture("truncated.pdf"), ExtractError::Malformed),
        (generated_fixture("no-text-layer.pdf"), ExtractError::NoText),
        (
            Path::new(FIXTURE_ROOT).join("encrypted.pdf"),
            ExtractError::Encrypted,
        ),
    ] {
        assert_eq!(
            extract_pdf(&path, &Limits::default()),
            Err(expected),
            "{}",
            path.display()
        );
    }
}

#[test]
fn default_page_limit_rejects_the_501_page_pdf() {
    let path = generated_fixture("over-500-pages.pdf");

    assert_eq!(
        extract_pdf(&path, &Limits::default()),
        Err(ExtractError::TooManyPages {
            pages: 501,
            limit: 500,
        })
    );
}

#[test]
fn file_size_limits_reject_oversized_and_valid_pdfs() -> std::io::Result<()> {
    let default_limit = 50_000_000;
    for (name, limit, limits) in [
        ("over-50mb.pdf", default_limit, Limits::default()),
        (
            "valid-3pages.pdf",
            10,
            Limits {
                max_file_bytes: 10,
                ..Limits::default()
            },
        ),
    ] {
        let path = generated_fixture(name);
        let bytes = fs::metadata(&path)?.len();

        assert_eq!(
            extract_pdf(&path, &limits),
            Err(ExtractError::TooLarge { bytes, limit }),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn custom_page_limit_rejects_the_valid_pdf() {
    let path = generated_fixture("valid-3pages.pdf");
    let limits = Limits {
        max_pages: 2,
        ..Limits::default()
    };

    assert_eq!(
        extract_pdf(&path, &limits),
        Err(ExtractError::TooManyPages { pages: 3, limit: 2 })
    );
}

#[test]
fn custom_text_limit_rejects_the_valid_pdf() {
    let path = generated_fixture("valid-3pages.pdf");
    let limits = Limits {
        max_text_bytes: 10,
        ..Limits::default()
    };

    assert_eq!(extract_pdf(&path, &limits), Err(ExtractError::TextTooLarge));
}

#[test]
fn extraction_errors_display_plain_language() {
    for error in [
        ExtractError::Timeout { secs: 2 },
        ExtractError::Crashed,
        ExtractError::TooLarge {
            bytes: 300,
            limit: 200,
        },
        ExtractError::TooManyPages {
            pages: 501,
            limit: 500,
        },
        ExtractError::Encrypted,
        ExtractError::NoText,
        ExtractError::Malformed,
        ExtractError::Io,
        ExtractError::TextTooLarge,
    ] {
        let message = error.to_string().to_ascii_lowercase();
        assert!(!message.trim().is_empty(), "{error:?} has no message");
        match error {
            ExtractError::TooLarge { limit, .. } => {
                assert!(message.contains(&format!("{limit} bytes")), "{message:?}");
            }
            ExtractError::TooManyPages { limit, .. } => {
                assert!(message.contains(&format!("{limit} pages")), "{message:?}");
            }
            _ => {}
        }
        for technical_detail in ["pdf_oxide", "xref", "panicked", "/", "\\", "{", "}"] {
            assert!(
                !message.contains(technical_detail),
                "{error:?} exposes {technical_detail:?} in {message:?}"
            );
        }
    }
}

#[test]
fn extracted_document_survives_a_json_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let document = extract_pdf(&generated_fixture("valid-3pages.pdf"), &Limits::default())?;

    let json = serde_json::to_string(&document)?;
    let decoded: ExtractedDocument = serde_json::from_str(&json)?;

    assert_eq!(decoded, document);
    Ok(())
}
