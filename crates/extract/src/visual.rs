//! Extract original page assets and their positions for evidence inspection.

use std::path::Path;

use pdf_oxide::{PdfDocument, editor::DocumentEditor};
use serde::Serialize;

use crate::pdf::{ExtractError, Limits, MAX_BLOCKS, layout, read_pdf, split_blocks};

const MAX_IMAGE_PIXELS: u64 = 12_000_000;
const MAX_REGIONS_PER_PAGE: usize = 128;

#[derive(Debug, Serialize)]
pub struct PageVisual {
    /// One-based original page, even when exported as a single-page PDF.
    pub source_page: u32,
    /// Embedded images in paint order, retaining their original PDF coordinates.
    pub images: Vec<ImageRegion>,
    /// Page-local table rows with a unique caption and supported column labels.
    pub labelled_table_rows: Vec<String>,
}

#[derive(Debug, Serialize)]
/// Coordinates and source identity for one embedded image.
pub struct ImageRegion {
    /// Zero-based image position in the source page's paint order.
    pub paint_order: usize,
    /// PDF user coordinates in x, y, width, height order.
    pub bbox_points: [f32; 4],
    /// Native pixel width.
    pub width: u32,
    /// Native pixel height.
    pub height: u32,
}

/// Export a standalone page while keeping its original page number and image positions
/// in the accompanying manifest. A page PDF retains vector artwork as well as rasters.
///
/// # Errors
/// Returns an extraction error for malformed, encrypted, oversized, or missing pages.
pub fn export_visual_page(
    path: &Path,
    page: u32,
    limits: &Limits,
) -> Result<(PageVisual, Vec<u8>), ExtractError> {
    let index = page.checked_sub(1).ok_or(ExtractError::InvalidPageWindow)? as usize;
    let bytes = read_pdf(path, limits.max_file_bytes)?;
    let pdf = PdfDocument::from_bytes(bytes.clone()).map_err(|_| ExtractError::Malformed)?;
    if pdf.is_encrypted() {
        return Err(ExtractError::Encrypted);
    }
    let pages = pdf.page_count().map_err(|_| ExtractError::Malformed)?;
    if pages > limits.max_pages {
        return Err(ExtractError::TooManyPages {
            pages,
            limit: limits.max_pages,
        });
    }
    if index >= pages {
        return Err(ExtractError::InvalidPageWindow);
    }
    let images = pdf
        .page_image_handles(index)
        .unwrap_or_default()
        .into_iter()
        .filter(|image| u64::from(image.width) * u64::from(image.height) <= MAX_IMAGE_PIXELS)
        .filter_map(|image| {
            let r = image.bbox;
            let bbox_points = [r.x, r.y, r.width, r.height];
            (bbox_points.into_iter().all(f32::is_finite) && r.width > 0.0 && r.height > 0.0)
                .then_some(ImageRegion {
                    paint_order: image.paint_order,
                    bbox_points,
                    width: image.width,
                    height: image.height,
                })
        })
        .take(MAX_REGIONS_PER_PAGE)
        .collect();
    let labelled_table_rows = pdf
        .extract_text(index)
        .ok()
        .filter(|text| text.len() <= limits.max_text_bytes)
        .and_then(|text| {
            let mut budget = MAX_BLOCKS;
            split_blocks(&text, &mut budget).ok()
        })
        .map(|blocks| {
            layout::page_table_rows(&pdf, index, &blocks)
                .into_iter()
                .map(|row| row.text)
                .collect()
        })
        .unwrap_or_default();
    drop(pdf);
    let mut editor = DocumentEditor::from_bytes(bytes).map_err(|_| ExtractError::Malformed)?;
    let exported = editor
        .extract_pages_to_bytes(&[index])
        .map_err(|_| ExtractError::Malformed)?;
    if exported.len() as u64 > limits.max_file_bytes {
        return Err(ExtractError::TooLarge {
            bytes: exported.len() as u64,
            limit: limits.max_file_bytes,
        });
    }
    Ok((
        PageVisual {
            source_page: page,
            images,
            labelled_table_rows,
        },
        exported,
    ))
}
