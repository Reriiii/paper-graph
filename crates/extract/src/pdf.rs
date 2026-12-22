//! Page-preserving PDF extraction for the isolated ingestion worker.

mod boxed_url;
#[cfg(any(feature = "ocr", feature = "ocr-ort"))]
mod chart;
pub(crate) mod layout;
#[cfg(any(feature = "ocr", feature = "ocr-ort"))]
mod ocr;
mod vector_chart;

/// Whether this binary includes the local OCR backend.
pub const OCR_ENABLED: bool = cfg!(any(feature = "ocr", feature = "ocr-ort"));

/// Keep the slower Tract backend on its original single-page deadline.
pub const OCR_WINDOW_SIZE: usize = if cfg!(feature = "ocr-ort") { 4 } else { 1 };

use std::fs::File;
use std::io::Read;
use std::ops::RangeInclusive;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use domain::error::ENCRYPTED_PDF_MESSAGE;
use pdf_oxide::PdfDocument;
use serde::{Deserialize, Serialize};
use thiserror::Error;

// Limit per-block allocation overhead even for millions of tiny paragraphs.
pub(crate) const MAX_BLOCKS: usize = 100_000;
pub(crate) const MIN_SCAN_CHARACTERS: usize = 32;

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
                .and_then(|mb| mb.checked_mul(1_000_000))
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
            max_file_bytes: 50_000_000,
            max_pages: 500,
            max_text_bytes: 50 * 1024 * 1024,
        }
    }
}

/// Untrusted PDF metadata, including a title inferred from the first page when possible.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    pub year: Option<i32>,
}

/// Reject blank or oversized titles, common placeholders, Word export labels
/// and document filenames. Other titles retain their original spelling.
pub fn usable_pdf_title(title: &str) -> bool {
    let title = title.trim();
    if title.is_empty() || title.chars().nth(500).is_some() {
        return false;
    }
    let lower = title.to_ascii_lowercase();
    !matches!(
        lower.as_str(),
        "untitled" | "document" | "unknown" | "no title"
    ) && !lower.starts_with("microsoft word -")
        && ![".doc", ".docx", ".pdf", ".tex"]
            .iter()
            .any(|ext| lower.ends_with(ext))
}

fn info_text(bytes: &[u8]) -> Option<String> {
    // Bound decoding even for huge dictionary values (four bytes per scalar plus BOM).
    if bytes.len() > 2003 {
        return None;
    }
    let text = if let Some(bytes) = bytes.strip_prefix(&[0xfe, 0xff]) {
        let (pairs, tail) = bytes.as_chunks::<2>();
        if !tail.is_empty() {
            return None;
        }
        char::decode_utf16(pairs.iter().copied().map(u16::from_be_bytes))
            .collect::<Result<String, _>>()
            .ok()?
    } else if let Some(bytes) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        std::str::from_utf8(bytes).ok()?.to_owned()
    } else {
        bytes
            .iter()
            .copied()
            .map(|byte| match byte {
                // The font lookup approximates these text-string entries.
                0x18..=0x1f => "˘ˇˆ˙˝˛˚˜".chars().nth(usize::from(byte - 0x18)),
                0x7f | 0xad => None,
                0x8d => Some('“'),
                0x8e => Some('”'),
                0xa0 => Some('€'),
                _ => pdf_oxide::fonts::font_dict::pdfdoc_encoding_lookup(byte),
            })
            .collect::<Option<String>>()?
    };
    let text = text.trim();
    (!text.is_empty() && text.chars().nth(500).is_none() && !text.contains(char::is_control))
        .then(|| text.to_owned())
}

fn creation_year(date: &str) -> Option<i32> {
    let year = date.strip_prefix("D:").unwrap_or(date).get(..4)?;
    if !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    year.parse().ok()
}

fn pdf_info(pdf: &PdfDocument) -> Option<PdfInfo> {
    let info = pdf
        .resolve_object(pdf.trailer().as_dict()?.get("Info")?)
        .ok()?;
    let dict = info.as_dict()?;
    let field = |key: &str| {
        let value = pdf.resolve_object(dict.get(key)?).ok()?;
        info_text(value.as_string()?)
    };
    Some(PdfInfo {
        title: field("Title").filter(|title| usable_pdf_title(title)),
        author: field("Author"),
        year: field("CreationDate").as_deref().and_then(creation_year),
    })
}

fn prominent_title(pdf: &PdfDocument) -> Option<String> {
    let spans = pdf.extract_spans(0).ok()?;
    let text = spans.iter().filter(|span| {
        span.font_size.is_finite()
            && span.font_size > 0.0
            && span.bbox.y.is_finite()
            && span.text.chars().any(char::is_alphabetic)
    });
    let mut sizes: Vec<_> = text.clone().take(256).map(|span| span.font_size).collect();
    sizes.sort_unstable_by(f32::total_cmp);
    let body_size = *sizes.get(sizes.len() / 2)?;
    let header: Vec<_> = text
        .take(12)
        .take_while(|span| !known_title(span.text.trim()))
        .collect();
    let largest = header
        .iter()
        .map(|span| span.font_size)
        .max_by(f32::total_cmp)?;
    if largest < body_size * 1.2 {
        return None;
    }

    // Include adjacent runs of the title font so wrapped titles keep every line.
    let mut title = String::new();
    let mut previous_y: Option<f32> = None;
    for span in header
        .into_iter()
        .skip_while(|span| span.font_size < largest * 0.95)
    {
        if span.font_size < largest * 0.95
            || previous_y.is_some_and(|y| (y - span.bbox.y).abs() > largest * 2.0)
        {
            break;
        }
        if span.text.chars().nth(500).is_some() {
            return None;
        }
        for word in span.text.split_whitespace() {
            if !title.is_empty() {
                title.push(' ');
            }
            title.push_str(word);
        }
        if title.chars().nth(500).is_some() {
            return None;
        }
        previous_y = Some(span.bbox.y);
    }
    (title.chars().filter(|c| c.is_alphabetic()).take(4).count() == 4
        && !title.contains(char::is_control)
        && usable_pdf_title(&title))
    .then_some(title)
}

/// A paper in reading order, retaining page boundaries for citations.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtractedDocument {
    /// PDF metadata used when scholarly lookup and model extraction are unavailable.
    #[serde(default)]
    pub info: PdfInfo,
    /// Number of pages in the original PDF.
    pub page_count: u32,
    /// All pages, including those without text.
    pub pages: Vec<ExtractedPage>,
    /// Last bibliography heading. A subsequent appendix or other section can end it.
    pub reference_start: Option<BlockRef>,
}

impl ExtractedDocument {
    /// Refresh the bibliography boundary after replacing recovered pages.
    pub fn refresh_reference_start(&mut self) {
        self.reference_start = last_reference_heading(&self.pages);
    }
}

/// A page of normalized text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedPage {
    /// One-based PDF page number.
    pub number: u32,
    /// Paragraphs and headings in reading order.
    pub blocks: Vec<TextBlock>,
}

impl ExtractedPage {
    /// Whether this page has too little searchable text for normal indexing.
    #[must_use]
    pub fn is_sparse(&self) -> bool {
        self.blocks
            .iter()
            .filter(|block| block.kind != BlockKind::ImageRegion)
            .flat_map(|block| block.text.chars())
            .filter(|c| c.is_alphanumeric())
            .take(MIN_SCAN_CHARACTERS)
            .count()
            < MIN_SCAN_CHARACTERS
    }
}

/// One nonempty unit of page text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBlock {
    /// Normalized text or a labelled table row.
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
    /// A figure or table caption retaining the printed label.
    Caption {
        /// Whether the printed label identifies a table.
        table: bool,
    },
    /// One extracted table row with its column labels.
    TableRow,
    /// Complete comparison column with a verified fill pattern and merged labels.
    PairedRow,
    /// Standalone expression with a printed equation number.
    Equation,
    /// Printed values read from a single chart series.
    ChartSeries,
    /// URL text enclosed by a colored rectangle on the original page.
    BoxedUrl,
    /// Location of an embedded image or original page for visual inspection.
    ImageRegion,
    /// Text recovered from one region of an original embedded image.
    OcrRegion {
        /// Zero-based image position in the source page's paint order.
        paint_order: usize,
        /// Left, top, right and bottom in the embedded image's pixel coordinates.
        bounds: [u32; 4],
    },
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
    /// An inclusive page range was reversed, out of bounds, or too large.
    #[error("The page window must start inside the PDF and contain between 1 and 8 pages.")]
    InvalidPageWindow,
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
    #[error("{ENCRYPTED_PDF_MESSAGE}")]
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
    extract_pdf_with_ocr(path, limits, None)
}

/// Extract a PDF and optionally recover text from scanned page images.
///
/// # Errors
/// Returns the same errors as [extract_pdf]. An unavailable OCR engine leaves native
/// text available and an image-only document can still return [ExtractError::NoText].
pub fn extract_pdf_with_ocr(
    path: &Path,
    limits: &Limits,
    ocr_model_dir: Option<&Path>,
) -> Result<ExtractedDocument, ExtractError> {
    extract_pdf_selected(path, limits, ocr_model_dir, None)
}

/// Inspect up to eight consecutive pages, keeping original one-based page numbers.
/// The last page is clipped to the document length. Empty pages are retained.
///
/// # Errors
/// Returns the same resource and parsing errors as [extract_pdf], and
/// [ExtractError::InvalidPageWindow] for an invalid selection.
pub fn extract_pdf_window(
    path: &Path,
    limits: &Limits,
    ocr_model_dir: Option<&Path>,
    window: RangeInclusive<u32>,
) -> Result<ExtractedDocument, ExtractError> {
    if *window.start() == 0 || window.is_empty() || window.end() - window.start() >= 8 {
        return Err(ExtractError::InvalidPageWindow);
    }
    extract_pdf_selected(path, limits, ocr_model_dir, Some(window))
}

fn extract_pdf_selected(
    path: &Path,
    limits: &Limits,
    ocr_model_dir: Option<&Path>,
    window: Option<RangeInclusive<u32>>,
) -> Result<ExtractedDocument, ExtractError> {
    let bytes = read_pdf(path, limits.max_file_bytes)?;
    catch_unwind(AssertUnwindSafe(|| {
        parse_pdf(bytes, limits, ocr_model_dir, window)
    }))
    .map_err(|_| {
        tracing::debug!("PDF parser panicked");
        ExtractError::Malformed
    })?
}

pub(crate) fn read_pdf(path: &Path, limit: u64) -> Result<Vec<u8>, ExtractError> {
    let file = File::open(path).map_err(|_| ExtractError::Io)?;
    let size = file.metadata().map_err(|_| ExtractError::Io)?.len();
    check_file_size(size, limit)?;
    // Also bound the read if the file grows after the metadata check.
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ExtractError::Io)?;
    check_file_size(bytes.len() as u64, limit)?;

    Ok(bytes)
}

fn check_file_size(bytes: u64, limit: u64) -> Result<(), ExtractError> {
    if bytes > limit {
        return Err(ExtractError::TooLarge { bytes, limit });
    }
    Ok(())
}

fn parser_error(error: pdf_oxide::Error) -> ExtractError {
    if matches!(error, pdf_oxide::Error::EncryptedPdf) {
        return ExtractError::Encrypted;
    }
    // Parser messages can contain untrusted document fragments.
    tracing::debug!(kind = ?std::mem::discriminant(&error), "PDF parsing failed");
    ExtractError::Malformed
}

fn parse_pdf(
    bytes: Vec<u8>,
    limits: &Limits,
    ocr_model_dir: Option<&Path>,
    window: Option<RangeInclusive<u32>>,
) -> Result<ExtractedDocument, ExtractError> {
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
    let selected = match &window {
        Some(range) if *range.start() <= page_count => {
            *range.start()..=(*range.end()).min(page_count)
        }
        Some(_) => return Err(ExtractError::InvalidPageWindow),
        None => 1..=page_count,
    };
    let mut pages = Vec::new();
    let mut remaining = limits.max_text_bytes;
    let mut blocks_left = MAX_BLOCKS;
    // Ignore isolated page numbers and watermarks. Require 50 alphanumerics
    // per page on average, capped at 200 so blank appendices don't disqualify a paper.
    let mut needed = count.clamp(1, 4) * 50;
    let mut has_image_region = false;
    #[cfg(any(feature = "ocr", feature = "ocr-ort"))]
    let mut ocr = ocr_model_dir.map(ocr::ScanOcr::new);
    #[cfg(not(any(feature = "ocr", feature = "ocr-ort")))]
    let _ = ocr_model_dir;
    for number in selected {
        let text = pdf
            .extract_text((number - 1) as usize)
            .map_err(parser_error)?;
        let has_native_url = text.contains("https://") || text.contains("http://");
        #[cfg(any(feature = "ocr", feature = "ocr-ort"))]
        let (text, regions, chart) = ocr
            .as_mut()
            .and_then(|ocr| ocr.recover(&pdf, (number - 1) as usize, &text, remaining))
            .map_or_else(
                || (text, Vec::new(), Vec::new()),
                |page| (page.text, page.regions, page.chart),
            );
        remaining = remaining
            .checked_sub(text.len())
            .ok_or(ExtractError::TextTooLarge)?;
        needed -= text
            .chars()
            .filter(|c| c.is_alphanumeric())
            .take(needed)
            .count();
        #[cfg(not(any(feature = "ocr", feature = "ocr-ort")))]
        let regions = Vec::new();
        #[cfg(not(any(feature = "ocr", feature = "ocr-ort")))]
        let chart: Vec<TextBlock> = Vec::new();
        let mut blocks = if regions.is_empty() {
            split_blocks(&text, &mut blocks_left)?
        } else {
            blocks_left = blocks_left
                .checked_sub(regions.len())
                .ok_or(ExtractError::TextTooLarge)?;
            regions
        };
        let vector_series = vector_chart::recover(&pdf, (number - 1) as usize, &blocks);
        for series in chart.into_iter().chain(vector_series) {
            if blocks_left == 0 || series.text.len() > remaining {
                break;
            }
            blocks_left -= 1;
            remaining -= series.text.len();
            blocks.push(series);
        }
        // Keep the native text as evidence when a table cannot be reconstructed.
        if !blocks.iter().any(|block| {
            matches!(block.kind, BlockKind::Heading { .. }) && is_reference_title(&block.text)
        }) {
            let table_rows = layout::page_table_rows(&pdf, (number - 1) as usize, &blocks);
            for row in table_rows {
                if blocks_left == 0 || row.text.len() > remaining {
                    break;
                }
                blocks_left -= 1;
                remaining -= row.text.len();
                blocks.push(row);
            }
        }
        if has_native_url {
            let urls = boxed_url::extract(&pdf, (number - 1) as usize);
            let bytes = urls.iter().map(|row| row.text.len()).sum::<usize>();
            if urls.len() <= blocks_left && bytes <= remaining {
                remaining -= bytes;
                blocks_left -= urls.len();
                blocks.extend(urls);
            }
        }
        if let Some(image) = crate::visual::dominant_image(&pdf, (number - 1) as usize) {
            let label = format!("{}{}.", domain::dto::IMAGE_REGION_PREFIX, image.paint_order);
            if blocks_left > 0 && label.len() <= remaining {
                remaining -= label.len();
                blocks_left -= 1;
                has_image_region = true;
                blocks.push(TextBlock {
                    text: label,
                    kind: BlockKind::ImageRegion,
                });
            }
        }
        if blocks_left > 0 && remaining >= domain::dto::PAGE_SNAPSHOT_LABEL.len() {
            let mut label = domain::dto::PAGE_SNAPSHOT_LABEL.to_owned();
            for caption in blocks
                .iter()
                .filter(|block| matches!(block.kind, BlockKind::Caption { .. }))
                .filter_map(|block| layout::caption_key(block.text.lines().next()?))
                .take(12)
            {
                if label.len() + caption.len() + 1 > remaining {
                    break;
                }
                label.push('\n');
                label.push_str(&caption);
            }
            remaining -= label.len();
            blocks_left -= 1;
            blocks.push(TextBlock {
                text: label,
                kind: BlockKind::ImageRegion,
            });
        }
        pages.push(ExtractedPage { number, blocks });
    }
    if window.is_none() && needed != 0 && !has_image_region {
        return Err(ExtractError::NoText);
    }
    let reference_start = last_reference_heading(&pages);
    Ok(ExtractedDocument {
        // A failure parsing optional metadata must not discard extracted pages.
        info: {
            let mut info = catch_unwind(AssertUnwindSafe(|| pdf_info(&pdf)))
                .ok()
                .flatten()
                .unwrap_or_default();
            if let Ok(Some(title)) = catch_unwind(AssertUnwindSafe(|| prominent_title(&pdf))) {
                info.title = Some(title);
            }
            info
        },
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

fn numbered_equation(line: &str) -> bool {
    let Some((expression, id)) = line.strip_suffix(')').and_then(|l| l.rsplit_once(" (")) else {
        return false;
    };
    (1..=4).contains(&id.len())
        && id.bytes().all(|v| v.is_ascii_digit())
        && expression.len() <= 240
        && expression.contains(['=', '≈', '≤', '≥', '∝'])
        && !expression
            .split_whitespace()
            .any(|w| w.len() > 12 && w.chars().all(char::is_alphabetic))
}

pub(crate) fn split_blocks(
    text: &str,
    blocks_left: &mut usize,
) -> Result<Vec<TextBlock>, ExtractError> {
    let mut blocks = Vec::new();
    let mut push = |block| {
        *blocks_left = blocks_left
            .checked_sub(1)
            .ok_or(ExtractError::TextTooLarge)?;
        blocks.push(block);
        Ok::<_, ExtractError>(())
    };
    let mut body = String::new();
    for line in text.lines().chain(std::iter::once("")) {
        let mut text = String::new();
        for word in line.split_whitespace() {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word);
        }
        let role = layout::caption_kind(&text)
            .or_else(|| numbered_equation(&text).then_some(BlockKind::Equation))
            .or_else(|| heading_level(&text).map(|level| BlockKind::Heading { level }));
        if text.is_empty() || role.is_some() {
            if !body.is_empty() {
                push(TextBlock {
                    text: std::mem::take(&mut body),
                    kind: BlockKind::Body,
                })?;
            }
            if let Some(kind) = role {
                push(TextBlock { text, kind })?;
            }
        } else if body.is_empty() {
            body = text;
        } else {
            body.push(' ');
            body.push_str(&text);
        }
    }
    Ok(blocks)
}

#[cfg(test)]
mod tests {
    #[test]
    fn isolate_only_numbered_expressions() {
        let blocks = super::split_blocks(
            "Where x is time.\ny = m x + b (17)\nSee Equation (17)",
            &mut 10,
        )
        .unwrap();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1].kind, super::BlockKind::Equation);
        assert_eq!(blocks[1].text, "y = m x + b (17)");
        assert!(!super::numbered_equation("x = 3 (x)"));
    }
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn block_limit_counts_headings_and_paragraphs_across_pages() -> Result<(), ExtractError> {
        let mut remaining = 2;
        split_blocks("Introduction\nbody", &mut remaining)?;
        assert_eq!(
            split_blocks("x", &mut remaining),
            Err(ExtractError::TextTooLarge)
        );
        Ok(())
    }

    #[test]
    fn settings_convert_megabytes_and_default_invalid_limits() {
        let mut settings = domain::settings::IngestSettings {
            max_file_mb: 2,
            max_pages: 9,
            ..Default::default()
        };
        let limits = Limits::from_settings(&settings);
        assert_eq!(limits.max_file_bytes, 2_000_000);
        assert_eq!(limits.max_pages, 9);
        settings.max_pages = -1;
        for mb in [0, -1, i64::MAX] {
            settings.max_file_mb = mb;
            assert_eq!(Limits::from_settings(&settings), Limits::default());
        }
    }

    #[test]
    fn fifty_decimal_megabytes_is_inclusive() {
        for limit in [
            Limits::default().max_file_bytes,
            Limits::from_settings(&Default::default()).max_file_bytes,
        ] {
            assert_eq!(check_file_size(50_000_000, limit), Ok(()));
            assert_eq!(
                check_file_size(50_000_001, limit),
                Err(ExtractError::TooLarge {
                    bytes: 50_000_001,
                    limit: 50_000_000
                })
            );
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
    fn decodes_bounded_info_strings_and_dates() {
        assert_eq!(info_text(b"\xfe\xff\0A\x03\xa9").as_deref(), Some("AΩ"));
        assert_eq!(info_text(b"\xfe\xff\0"), None);
        assert_eq!(info_text(b" Ren\xe9 \x84 A ").as_deref(), Some("René — A"));
        assert_eq!(info_text(b"Ada").as_deref(), Some("Ada"));
        assert_eq!(info_text(&[b'x'; 501]), None);
        assert_eq!(creation_year("D:20241231000000Z"), Some(2024));
        assert_eq!(creation_year("D:20"), None);
        for title in [" ", "Untitled", "Microsoft Word - draft3.docx", "draft.PDF"] {
            assert!(!usable_pdf_title(title));
        }
        assert!(usable_pdf_title("A Study of Graphs"));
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
    fn table_rows_headers_and_fragments_stay_in_the_body() -> Result<(), ExtractError> {
        let mut remaining = MAX_BLOCKS;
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
                split_blocks(line, &mut remaining)?,
                [TextBlock {
                    text: line.into(),
                    kind: BlockKind::Body
                }],
                "{line}"
            );
        }
        Ok(())
    }

    #[test]
    fn captions_split_from_neighboring_prose_without_becoming_headings() -> Result<(), ExtractError>
    {
        let mut budget = MAX_BLOCKS;
        let blocks = split_blocks(
            "Nearby prose\nTable 2: Recognition results\nCedar 34.08\nFigure 3. Complex sample\nMore prose",
            &mut budget,
        )?;
        assert_eq!(
            blocks.iter().map(|block| &block.kind).collect::<Vec<_>>(),
            [
                &BlockKind::Body,
                &BlockKind::Caption { table: true },
                &BlockKind::Body,
                &BlockKind::Caption { table: false },
                &BlockKind::Body,
            ]
        );
        Ok(())
    }

    #[test]
    fn paragraphs_and_titles_break_line_runs() -> Result<(), ExtractError> {
        let mut remaining = MAX_BLOCKS;
        let blocks = split_blocks(
            "  first\t line\r\nwrapped\n  \n next\n2.1  Results\nbody\n\n",
            &mut remaining,
        )?;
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
        Ok(())
    }

    #[test]
    fn last_reference_heading_wins_over_contents_and_earlier_titles() -> Result<(), ExtractError> {
        let mut remaining = MAX_BLOCKS;
        let pages = [
            ExtractedPage {
                number: 1,
                blocks: split_blocks("References", &mut remaining)?,
            },
            ExtractedPage {
                number: 2,
                blocks: split_blocks(
                    "Bibliography\n6. LITERATURE CITED\nReferences in prose.",
                    &mut remaining,
                )?,
            },
        ];
        assert_eq!(
            last_reference_heading(&pages),
            Some(BlockRef { page: 2, block: 1 })
        );
        Ok(())
    }

    #[test]
    fn reads_info_from_pdf_trailer() -> Result<(), Box<dyn std::error::Error>> {
        // Insert after the xref table so all existing file offsets stay valid.
        let mut bytes = std::fs::read(fixture("valid-3pages.pdf"))?;
        let root = b"/Root 1 0 R";
        let at = bytes
            .windows(root.len())
            .rposition(|s| s == root)
            .ok_or("missing root")?;
        let info = b"/Info << /Title <FEFF004103A9> /Author (Ada) /CreationDate (D:20240501) >> ";
        bytes.splice(at..at, info.iter().copied());
        let doc = parse_pdf(bytes, &Limits::default(), None, None)?;
        assert_eq!(doc.info.title.as_deref(), Some("AΩ"));
        assert_eq!(doc.info.author.as_deref(), Some("Ada"));
        assert_eq!(doc.info.year, Some(2024));
        Ok(())
    }

    #[test]
    fn pages_and_reference_boundary() -> Result<(), ExtractError> {
        let doc = extract_pdf(&fixture("valid-3pages.pdf"), &Limits::default())?;
        assert_eq!(doc.info, PdfInfo::default());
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
