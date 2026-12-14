//! Adds temporary PDF annotations in the isolated worker.

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use pdf_oxide::{
    api::Pdf,
    search::{SearchOptions, SearchResult},
};

use crate::pdf::{ExtractError, Limits, read_pdf};

pub(crate) const MAX_QUOTE_CHARS: usize = 300;
const MAX_QUOTE_BYTES: u64 = (MAX_QUOTE_CHARS * 4) as u64;

/// Writes a PDF with transient highlight annotations, or no bytes on an unmatched quote.
pub fn run_preview_child(
    file: &Path,
    page: usize,
    limits: &Limits,
    input: impl Read,
    mut output: impl Write,
) -> ExitCode {
    let mut quote = String::new();
    if input
        .take(MAX_QUOTE_BYTES + 1)
        .read_to_string(&mut quote)
        .is_err()
        || quote.len() as u64 > MAX_QUOTE_BYTES
        || quote.chars().count() > MAX_QUOTE_CHARS
    {
        return ExitCode::FAILURE;
    }
    match annotate(file, page, limits, &quote) {
        Ok(Some(bytes))
            if output
                .write_all(&bytes)
                .and_then(|()| output.flush())
                .is_ok() =>
        {
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

fn annotate(
    file: &Path,
    page: usize,
    limits: &Limits,
    quote: &str,
) -> Result<Option<Vec<u8>>, ExtractError> {
    let Some(page_index) = page.checked_sub(1) else {
        return Ok(None);
    };
    let pattern = quote_pattern(quote);
    if pattern.is_empty() {
        return Ok(None);
    }
    let bytes = read_pdf(file, limits.max_file_bytes)?;
    let mut pdf = Pdf::from_bytes(bytes).map_err(|_| ExtractError::Malformed)?;
    let page_count = pdf.page_count().map_err(|_| ExtractError::Malformed)?;
    if page_count > limits.max_pages || page_index >= page_count {
        return Ok(None);
    }
    let options = SearchOptions::new()
        .with_page_range(page_index, page_index)
        .with_max_results(2);
    let search = |pdf: &mut Pdf, pattern: &str| {
        pdf.search_with_options(pattern, options.clone())
            .map_err(|_| ExtractError::Malformed)
    };
    let mut matches = search(&mut pdf, &pattern)?;
    // A saved excerpt may continue onto the next page or end in a different
    // PDF reading order. Anchor the longest unique prefix on the cited page.
    let words: Vec<_> = quote.split_whitespace().collect();
    for length in [24, 16, 10] {
        if !matches.is_empty() {
            break;
        }
        let Some(prefix) = words.get(..length).filter(|_| length < words.len()) else {
            continue;
        };
        let prefix = quote_pattern(&prefix.join(" "));
        matches = search(&mut pdf, &format!("{prefix}(?:\\s|$)"))?;
    }
    let [found] = matches.as_slice() else {
        return Ok(None);
    };
    // A single union rectangle can cover unrelated text in a neighboring column.
    let highlights: Vec<SearchResult> = found
        .span_boxes
        .iter()
        .filter(|rect| {
            [rect.x, rect.y, rect.width, rect.height]
                .into_iter()
                .all(f32::is_finite)
                && rect.width > 0.
                && rect.height > 0.
        })
        .map(|&bbox| SearchResult {
            page: page_index,
            bbox,
            text: String::new(),
            start_index: 0,
            end_index: 0,
            span_boxes: Vec::new(),
        })
        .collect();
    if highlights.is_empty() {
        return Ok(None);
    }
    pdf.highlight_matches(&highlights, [1., 0.83, 0.24])
        .map_err(|_| ExtractError::Malformed)?;
    let bytes = pdf.save_to_bytes().map_err(|_| ExtractError::Malformed)?;
    Ok(Some(bytes))
}

fn quote_pattern(quote: &str) -> String {
    let mut pattern = String::new();
    for word in quote.split_whitespace() {
        if !pattern.is_empty() {
            pattern.push_str(r"\s+");
        }
        for ch in word.chars() {
            if matches!(ch, ']' | ')' | ',' | ';' | ':' | '.') {
                pattern.push_str(r"\s*");
            }
            if matches!(
                ch,
                '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
            ) {
                pattern.push('\\');
            }
            pattern.push(ch);
            if matches!(ch, '[' | '(') {
                pattern.push_str(r"\s*");
            }
        }
    }
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_oxide::{PdfDocument, annotation_types::AnnotationSubtype};

    #[test]
    fn highlights_the_fixture_without_changing_the_original()
    -> Result<(), Box<dyn std::error::Error>> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/pdf/generated/paper-title.pdf");
        let original = std::fs::read(&file)?;
        let output = annotate(
            &file,
            1,
            &Limits::default(),
            "This synthetic study compares approaches to learning from limited observations.\nWe describe the method",
        )?.ok_or("expected annotated PDF")?;
        let pdf = PdfDocument::from_bytes(output)?;
        assert_eq!(pdf.page_count()?, 1);
        assert!(
            pdf.get_annotations(0)?
                .iter()
                .any(|item| item.subtype_enum == AnnotationSubtype::Highlight)
        );
        assert!(pdf.extract_text(0)?.contains("limited observations"));
        assert_eq!(std::fs::read(&file)?, original);
        assert!(annotate(&file, 2, &Limits::default(), "This synthetic study")?.is_none());
        assert!(annotate(&file, 1, &Limits::default(), "The missing phrase")?.is_none());
        Ok(())
    }
}
