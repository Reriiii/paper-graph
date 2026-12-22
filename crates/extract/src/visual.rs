//! Extract original page assets and their positions for evidence inspection.

use std::path::Path;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use domain::dto::PdfVisual;
use pdf_oxide::{
    PdfDocument, PdfImageHandle,
    editor::DocumentEditor,
    rendering::{RenderOptions, render_page},
};
use serde::Serialize;

use crate::pdf::{ExtractError, Limits, MAX_BLOCKS, layout, read_pdf, split_blocks};

const MAX_IMAGE_PIXELS: u64 = 12_000_000;
const MAX_REGIONS_PER_PAGE: usize = 128;
pub(crate) const MAX_IMAGE_DATA_BYTES: usize = 8 * 1024 * 1024;

/// Wrap an existing bounded PNG as inline data, without invoking an image decoder.
pub fn inline_png(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_IMAGE_DATA_BYTES / 2 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut uri = "data:image/png;base64,".to_owned();
    STANDARD.encode_string(bytes, &mut uri);
    Some(uri)
}

/// Find a single substantial image based on its placement on the original page.
pub(crate) fn dominant_image(pdf: &PdfDocument, index: usize) -> Option<PdfImageHandle<'_>> {
    let mut images = pdf.page_image_handles(index).ok()?;
    if images.len() > MAX_REGIONS_PER_PAGE {
        return None;
    }
    let area = |image: &PdfImageHandle| image.bbox.width * image.bbox.height;
    images.retain(|image| {
        let r = image.bbox;
        image.width >= 240
            && image.height >= 120
            && [r.x, r.y, r.width, r.height, area(image)]
                .into_iter()
                .all(f32::is_finite)
            && r.width >= 100.0
            && r.height >= 70.0
    });
    images.sort_unstable_by(|a, b| area(b).total_cmp(&area(a)));
    let mut images = images.into_iter();
    let selected = images.next()?;
    if u64::from(selected.width) * u64::from(selected.height) > MAX_IMAGE_PIXELS
        || images
            .next()
            .is_some_and(|other| area(&other) * 2.0 >= area(&selected))
    {
        return None;
    }
    Some(selected)
}

pub(crate) fn read_image_region(
    path: &Path,
    page: u32,
    visual: PdfVisual,
    limits: &Limits,
) -> Result<Option<String>, ExtractError> {
    let index = page.checked_sub(1).ok_or(ExtractError::InvalidPageWindow)? as usize;
    let pdf = PdfDocument::from_bytes(read_pdf(path, limits.max_file_bytes)?)
        .map_err(|_| ExtractError::Malformed)?;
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
    let uri = match visual {
        PdfVisual::Embedded(order) => {
            let Some(handle) =
                dominant_image(&pdf, index).filter(|image| image.paint_order == order)
            else {
                return Ok(None);
            };
            handle
                .decode()
                .and_then(|image| image.to_base64_data_uri())
                .map_err(|_| ExtractError::Malformed)?
        }
        PdfVisual::Page => {
            let mut options = RenderOptions::with_dpi(160).as_jpeg(90);
            options.max_output_pixels = 2_000_000;
            options.render_annotations = false;
            let image = render_page(&pdf, index, &options).map_err(|_| ExtractError::Malformed)?;
            if image.data.is_empty() || image.data.len() > MAX_IMAGE_DATA_BYTES / 2 {
                return Ok(None);
            }
            let mut uri = "data:image/jpeg;base64,".to_owned();
            STANDARD.encode_string(image.data, &mut uri);
            uri
        }
    };
    Ok((uri.len() <= MAX_IMAGE_DATA_BYTES).then_some(uri))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn illustrated_pdf(competing_region: bool) -> Result<PdfDocument, Box<dyn std::error::Error>> {
        let mut page = "q 250 0 0 160 10 200 cm /P Do Q\n".to_owned();
        if competing_region {
            page.push_str("q 250 0 0 160 10 20 cm /P Do Q\n");
        }
        let pixels = vec![127; 250 * 160];
        let objects = [
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << /XObject << /P 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
            [b"<< /Type /XObject /Subtype /Image /Width 250 /Height 160 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 40000 >>\nstream\n".as_slice(),
                &pixels, b"\nendstream"].concat(),
            format!("<< /Length {} >>\nstream\n{page}endstream", page.len()).into_bytes(),
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            writeln!(pdf, "{} 0 obj", index + 1)?;
            pdf.extend_from_slice(object);
            writeln!(pdf, "\nendobj")?;
        }
        let xref = pdf.len();
        writeln!(pdf, "xref\n0 6\n0000000000 65535 f ")?;
        for offset in offsets {
            writeln!(pdf, "{offset:010} 00000 n ")?;
        }
        writeln!(
            pdf,
            "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
        )?;
        Ok(PdfDocument::from_bytes(pdf)?)
    }

    #[test]
    fn extraction_selects_an_original_image_only_when_its_placement_is_unique()
    -> Result<(), Box<dyn std::error::Error>> {
        let pdf = illustrated_pdf(false)?;
        let image = dominant_image(&pdf, 0).ok_or("expected the one original image")?;
        assert_eq!((image.width, image.height), (250, 160));
        assert!(
            image
                .decode()?
                .to_base64_data_uri()?
                .starts_with("data:image/png;base64,")
        );
        assert!(dominant_image(&illustrated_pdf(true)?, 0).is_none());
        Ok(())
    }

    #[test]
    fn vector_page_is_available_as_a_bounded_original_visual()
    -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/pdf/generated/paper-title.pdf");
        let limits = Limits::default();
        assert!(read_image_region(&path, 1, PdfVisual::Embedded(0), &limits)?.is_none());
        let rendered = read_image_region(&path, 1, PdfVisual::Page, &limits)?
            .ok_or("expected a rendered PDF page")?;
        assert!(rendered.starts_with("data:image/jpeg;base64,/9j/"));
        assert!(rendered.len() < MAX_IMAGE_DATA_BYTES);
        assert!(matches!(
            read_image_region(&path, 99, PdfVisual::Page, &limits),
            Err(ExtractError::InvalidPageWindow)
        ));
        Ok(())
    }
}
