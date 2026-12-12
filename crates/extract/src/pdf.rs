//! Page-preserving PDF extraction for the isolated ingestion worker.

use std::fs::File;
use std::io::Read;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use pdf_oxide::PdfDocument;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Resource budgets for one PDF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// Maximum size on disk.
    pub max_file_bytes: u64,
    /// Maximum number of pages, including blank ones.
    pub max_pages: usize,
    /// Maximum total UTF-8 bytes before whitespace normalization.
    pub max_text_bytes: usize,
}

impl Limits {
    /// Apply validated ingestion settings, falling back per field for invalid budgets.
    pub fn from_settings(settings: &domain::settings::IngestSettings) -> Self {
        let defaults = Self::default();
        Self {
            max_file_bytes: u64::try_from(settings.max_file_mb)
                .ok()
                .filter(|&mb| mb > 0)
                .and_then(|mb| mb.checked_mul(1024 * 1024))
                .unwrap_or(defaults.max_file_bytes),
            max_pages: usize::try_from(settings.max_pages)
                .ok()
                .filter(|&pages| pages > 0)
                .unwrap_or(defaults.max_pages),
            ..defaults
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_file_bytes: 50 * 1024 * 1024,
            max_pages: 500,
            max_text_bytes: 50 * 1024 * 1024,
        }
    }
}

/// Untrusted title/author/year from the PDF information dictionary (all optional).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    pub year: Option<i32>,
}

/// A paper in reading order, retaining page boundaries for citations.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtractedDocument {
    /// Document information dictionary fields, used as the last metadata fallback (T051 fills it).
    #[serde(default)]
    pub info: PdfInfo,
    /// Number of pages in the original PDF.
    pub page_count: u32,
    /// All pages, including those without text.
    pub pages: Vec<ExtractedPage>,
    /// Last bibliography heading, marking the reference section through EOF.
    pub reference_start: Option<BlockRef>,
}

/// A page of normalized text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedPage {
    /// One-based PDF page number.
    pub number: u32,
    /// Paragraphs and headings in reading order.
    pub blocks: Vec<TextBlock>,
}

/// One nonempty unit of page text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    /// Text with whitespace runs collapsed to single spaces.
    pub text: String,
    /// Structural role inferred from the original lines.
    pub kind: BlockKind,
}

/// Role of a text block in the paper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlockKind {
    /// A section title.
    Heading {
        /// Numbering depth, starting at one.
        level: u8,
    },
    /// Ordinary paragraph.
    Body,
}

/// Address of a block in an extracted document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockRef {
    /// One-based page number.
    pub page: u32,
    /// Zero-based index in that page's blocks.
    pub block: usize,
}

/// User-facing failure for a single source, safe to send over the worker protocol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Error)]
pub enum ExtractError {
    /// The parent stopped the extraction process at its deadline.
    #[error("Processing this PDF took too long and was stopped.")]
    Timeout {
        /// Configured timeout in seconds.
        secs: u64,
    },
    /// The child failed to return a response.
    #[error("The PDF could not be processed (the extractor stopped unexpectedly).")]
    Crashed,
    /// File exceeded the input budget.
    #[error("The PDF is {bytes} bytes. The file size limit is {limit} bytes.")]
    TooLarge {
        /// Observed file size.
        bytes: u64,
        /// Allowed bytes.
        limit: u64,
    },
    /// Page count exceeded the configured maximum.
    #[error("The PDF has {pages} pages. The limit is {limit} pages.")]
    TooManyPages {
        /// Reported page count.
        pages: usize,
        /// Allowed pages.
        limit: usize,
    },
    /// The PDF requires decryption.
    #[error("The PDF is encrypted. Please upload an unlocked copy.")]
    Encrypted,
    /// Too little readable text to index.
    #[error("No extractable text: the PDF may be a scan.")]
    NoText,
    /// Parsing failed.
    #[error("The PDF could not be processed. It may be damaged or incomplete.")]
    Malformed,
    /// The file was inaccessible.
    #[error("The PDF file could not be read.")]
    Io,
    /// Extracted text exceeded the output budget.
    #[error("The PDF contains too much text to process.")]
    TextTooLarge,
}

/// Extract a local PDF using pdf_oxide's default reading order.
///
/// Run in the extraction subprocess. Catching unwinds cannot contain aborts or
/// enforce the parent process's timeout.
///
/// # Errors
/// Returns [`ExtractError::Io`] on file access failure, [`ExtractError::Encrypted`]
/// for locked files, [`ExtractError::Malformed`] for parser failures, or
/// [`ExtractError::NoText`] for insufficient text. Resource violations return
/// [`ExtractError::TooLarge`], [`ExtractError::TooManyPages`] or [`ExtractError::TextTooLarge`].
pub fn extract_pdf(path: &Path, limits: &Limits) -> Result<ExtractedDocument, ExtractError> {
    let file = File::open(path).map_err(|_| ExtractError::Io)?;
    let size = file.metadata().map_err(|_| ExtractError::Io)?.len();
    let limit = limits.max_file_bytes;
    if size > limit {
        return Err(ExtractError::TooLarge { bytes: size, limit });
    }
    // Also bound the read if the file grows after the metadata check.
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ExtractError::Io)?;
    if bytes.len() as u64 > limit {
        return Err(ExtractError::TooLarge {
            bytes: bytes.len() as u64,
            limit,
        });
    }

    catch_unwind(AssertUnwindSafe(|| parse_pdf(bytes, limits))).map_err(|_| {
        tracing::debug!("PDF parser panicked");
        ExtractError::Malformed
    })?
}

fn parser_error(error: pdf_oxide::Error) -> ExtractError {
    if matches!(error, pdf_oxide::Error::EncryptedPdf) {
        return ExtractError::Encrypted;
    }
    // Parser messages can contain untrusted document fragments.
    tracing::debug!(kind = ?std::mem::discriminant(&error), "PDF parsing failed");
    ExtractError::Malformed
}

fn parse_pdf(bytes: Vec<u8>, limits: &Limits) -> Result<ExtractedDocument, ExtractError> {
    let pdf = PdfDocument::from_bytes(bytes).map_err(parser_error)?;
    if pdf.is_encrypted() {
        return Err(ExtractError::Encrypted);
    }
    let count = pdf.page_count().map_err(parser_error)?;
    if count > limits.max_pages {
        return Err(ExtractError::TooManyPages {
            pages: count,
            limit: limits.max_pages,
        });
    }
    let page_count = u32::try_from(count).map_err(|_| ExtractError::Malformed)?;
    let mut pages = Vec::new();
    let mut remaining = limits.max_text_bytes;
    // Ignore isolated page numbers and watermarks. Require 50 alphanumerics
    // per page on average, capped at 200 so blank appendices don't disqualify a paper.
    let mut needed = count.clamp(1, 4) * 50;
    for number in 1..=page_count {
        let text = pdf
            .extract_text((number - 1) as usize)
            .map_err(parser_error)?;
        remaining = remaining
            .checked_sub(text.len())
            .ok_or(ExtractError::TextTooLarge)?;
        needed -= text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(needed)
            .count();
        let blocks = split_blocks(&text);
        pages.push(ExtractedPage { number, blocks });
    }
    if needed != 0 {
        return Err(ExtractError::NoText);
    }
    let reference_start = last_reference_heading(&pages);
    Ok(ExtractedDocument {
        info: PdfInfo::default(),
        page_count,
        pages,
        reference_start,
    })
}

fn last_reference_heading(pages: &[ExtractedPage]) -> Option<BlockRef> {
    pages.iter().rev().find_map(|page| {
        let block = page.blocks.iter().rposition(|b| {
            matches!(b.kind, BlockKind::Heading { .. })
                && is_reference_title(heading_parts(&b.text).1)
        })?;
        Some(BlockRef {
            page: page.number,
            block,
        })
    })
}

fn is_reference_title(title: &str) -> bool {
    ["references", "bibliography", "literature cited"]
        .iter()
        .any(|name| title.eq_ignore_ascii_case(name))
}

fn known_title(title: &str) -> bool {
    is_reference_title(title)
        || [
            "abstract",
            "introduction",
            "related work",
            "background",
            "method",
            "methods",
            "approach",
            "experiments",
            "results",
            "discussion",
            "conclusion",
            "conclusions",
            "limitations",
            "acknowledgments",
            "acknowledgements",
            "appendix",
        ]
        .iter()
        .any(|name| title.eq_ignore_ascii_case(name))
}

fn digits(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
}

// Table rows often contain decimal scores. Conference running headers can
// pass even the 60% alphabetic threshold, so exclude their common opening.
fn plausible_title(title: &str) -> bool {
    if !title.starts_with(char::is_uppercase)
        || title.starts_with("Proceedings of ")
        || title.split_whitespace().any(|word| {
            word.split_once('.')
                .is_some_and(|(a, b)| digits(a) && digits(b))
        })
    {
        return false;
    }
    let chars = title.chars().filter(|c| !c.is_whitespace()).count();
    let letters = title.chars().filter(|c| c.is_alphabetic()).count();
    letters.saturating_mul(5) >= chars.saturating_mul(3)
}

fn heading_parts(line: &str) -> (Option<u8>, &str) {
    const ROMAN: [&str; 20] = [
        "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV",
        "XV", "XVI", "XVII", "XVIII", "XIX", "XX",
    ];
    if let Some((prefix, title)) = line.split_once(' ') {
        let label = prefix.strip_suffix('.').unwrap_or(prefix);
        let depth = label.split('.').take(4).count();
        if depth <= 3
            && label.split('.').all(|part| part.len() <= 2 && digits(part))
            && plausible_title(title)
        {
            return (Some(depth as u8), title);
        }
        if prefix.ends_with('.') && ROMAN.contains(&label) {
            return (plausible_title(title).then_some(1), title);
        }
        // A bare letter is ambiguous (especially the article "A").
        if label.len() == 1 && label.bytes().all(|b| b.is_ascii_uppercase()) && known_title(title) {
            return (Some(1), title);
        }
    }
    (None, line)
}

/// Only short, standalone, non-sentence lines qualify. Numbering supplies
/// depth and permits novel titles. Unnumbered lines must match a known title.
fn heading_level(line: &str) -> Option<u8> {
    if line.ends_with('.') || line.split_whitespace().take(13).count() > 12 {
        return None;
    }
    let (level, title) = heading_parts(line);
    level.or_else(|| known_title(title).then_some(1))
}

fn split_blocks(text: &str) -> Vec<TextBlock> {
    let mut blocks = Vec::new();
    let mut body = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        let mut text = String::new();
        for word in line.split_whitespace() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
        let heading = heading_level(&text);
        if text.is_empty() || heading.is_some() {
            if !body.is_empty() {
                blocks.push(TextBlock {
                    text: std::mem::take(&mut body),
                    kind: BlockKind::Body,
                });
            }
            if let Some(level) = heading {
                blocks.push(TextBlock {
                    text,
                    kind: BlockKind::Heading { level },
                });
            }
        } else if body.is_empty() {
            body = text;
        } else {
            body.push(' ');
            body.push_str(&text);
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn settings_convert_megabytes_and_default_invalid_limits() {
        let mut settings = domain::settings::IngestSettings {
            max_file_mb: 2,
            max_pages: 9,
            ..Default::default()
        };
        let limits = Limits::from_settings(&settings);
        assert_eq!(limits.max_file_bytes, 2 * 1024 * 1024);
        assert_eq!(limits.max_pages, 9);
        settings.max_pages = -1;
        for mb in [0, -1, i64::MAX] {
            settings.max_file_mb = mb;
            assert_eq!(Limits::from_settings(&settings), Limits::default());
        }
    }

    fn fixture(name: &str) -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf");
        let path = root.join("generated").join(name);
        assert!(
            path.is_file(),
            "Missing {name}. Run `cargo xtask fixtures` first."
        );
        path
    }

    #[test]
    fn headings_require_a_short_title_or_numbering() {
        for (line, expected) in [
            ("Introduction", Some(1)),
            ("1 Introduction", Some(1)),
            ("2.3 Results", Some(2)),
            ("2.3 Results on GLUE", Some(2)),
            ("3.1.2 Ablation Studies", Some(3)),
            ("99.10.12 Methods", Some(3)),
            ("2.3.4. New insights", Some(3)),
            ("IV. METHOD", Some(1)),
            ("XX. Discussion", Some(1)),
            ("References", Some(1)),
            ("Bibliography", Some(1)),
            ("A Appendix", Some(1)),
            ("RELATED WORK", Some(1)),
            ("Acknowledgements", Some(1)),
            ("Literature Cited", Some(1)),
            ("In this paper we propose.", None),
            ("Table 2: Results on GLUE.", None),
            ("1 The first sentence.", None),
            ("A new result", None),
            (
                "1 Two three four five six seven eight nine ten eleven twelve thirteen",
                None,
            ),
            ("References to other papers", None),
        ] {
            assert_eq!(heading_level(line), expected, "{line}");
        }
    }

    #[test]
    fn table_rows_headers_and_fragments_stay_in_the_body() {
        for line in [
            "1 BERT 80.5 84.6",
            "3 45.2 67.1",
            "2019 Association for Computational Linguistics",
            "12 Proceedings of NAACL-HLT 2019",
            "I. e. this is a sentence fragment",
            "MD. Smith reported",
            "XXI. Methods",
            "1.123 Results",
            "1.2.3.4 Evaluation",
            "2 lowercase title",
            "2 ABC 1234",
            "IV. Classification accuracy 80.5",
        ] {
            assert_eq!(
                split_blocks(line),
                [TextBlock {
                    text: line.into(),
                    kind: BlockKind::Body
                }],
                "{line}"
            );
        }
    }

    #[test]
    fn paragraphs_and_titles_break_line_runs() {
        let blocks = split_blocks("  first\t line\r\nwrapped\n  \n next\n2.1  Results\nbody\n\n");
        assert_eq!(
            blocks,
            [
                TextBlock {
                    text: "first line wrapped".into(),
                    kind: BlockKind::Body
                },
                TextBlock {
                    text: "next".into(),
                    kind: BlockKind::Body
                },
                TextBlock {
                    text: "2.1 Results".into(),
                    kind: BlockKind::Heading { level: 2 }
                },
                TextBlock {
                    text: "body".into(),
                    kind: BlockKind::Body
                },
            ]
        );
    }

    #[test]
    fn last_reference_heading_wins_over_contents_and_earlier_titles() {
        let pages = [
            ExtractedPage {
                number: 1,
                blocks: split_blocks("References"),
            },
            ExtractedPage {
                number: 2,
                blocks: split_blocks("Bibliography\n6. LITERATURE CITED\nReferences in prose."),
            },
        ];
        assert_eq!(
            last_reference_heading(&pages),
            Some(BlockRef { page: 2, block: 1 })
        );
    }

    #[test]
    fn pages_and_reference_boundary() -> Result<(), ExtractError> {
        let doc = extract_pdf(&fixture("valid-3pages.pdf"), &Limits::default())?;
        assert_eq!(doc.page_count, 3);
        assert_eq!(doc.pages.len(), 3);
        for (page, (number, marker)) in doc.pages.iter().zip([
            (1, "PAGE ONE ALPHA"),
            (2, "PAGE TWO BETA"),
            (3, "PAGE THREE GAMMA"),
        ]) {
            assert_eq!(page.number, number);
            assert!(
                page.blocks.iter().any(|b| b.text.contains(marker)),
                "{page:?}"
            );
        }
        assert!(
            doc.pages
                .iter()
                .flat_map(|p| &p.blocks)
                .any(|b| b.text == "Introduction" && b.kind == BlockKind::Heading { level: 1 }),
            "{doc:?}"
        );
        assert_eq!(
            doc.reference_start,
            Some(BlockRef { page: 3, block: 1 }),
            "{doc:?}"
        );
        Ok(())
    }

    #[test]
    fn columns_are_in_reading_order() -> Result<(), ExtractError> {
        let doc = extract_pdf(&fixture("two-column.pdf"), &Limits::default())?;
        let text = doc
            .pages
            .iter()
            .flat_map(|p| &p.blocks)
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            text.split_once("RIGHT COLUMN SECOND")
                .is_some_and(|(before, _)| before.contains("LEFT COLUMN FIRST")
                    && before.contains("Gamma ends")),
            "{text}"
        );
        Ok(())
    }

    #[test]
    fn rejects_inaccessible_or_unusable_files() {
        let encrypted =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pdf/encrypted.pdf");
        for (path, error) in [
            (encrypted.with_extension("missing"), ExtractError::Io),
            (encrypted, ExtractError::Encrypted),
            (fixture("no-text-layer.pdf"), ExtractError::NoText),
            (fixture("truncated.pdf"), ExtractError::Malformed),
            (fixture("malformed.pdf"), ExtractError::Malformed),
        ] {
            assert_eq!(
                extract_pdf(&path, &Limits::default()),
                Err(error),
                "{path:?}"
            );
        }
    }

    #[test]
    fn checks_input_limits_before_extraction() {
        let limits = Limits {
            max_text_bytes: 0,
            ..Limits::default()
        };
        assert_eq!(
            extract_pdf(&fixture("over-500-pages.pdf"), &limits),
            Err(ExtractError::TooManyPages {
                pages: 501,
                limit: 500
            })
        );
        let small = Limits {
            max_file_bytes: 1000,
            ..limits
        };
        assert!(matches!(
            extract_pdf(&fixture("valid-3pages.pdf"), &small),
            Err(ExtractError::TooLarge { limit: 1000, .. })
        ));
    }

    #[test]
    fn text_limit_is_cumulative() {
        let limits = Limits {
            max_text_bytes: 150,
            ..Limits::default()
        };
        assert_eq!(
            extract_pdf(&fixture("valid-3pages.pdf"), &limits),
            Err(ExtractError::TextTooLarge)
        );
    }
}
