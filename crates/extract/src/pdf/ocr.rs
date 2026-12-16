//! Optional CPU OCR for pages with little native text.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use pdf_oxide::{
    PdfDocument,
    ocr::{DetResizeStrategy, OcrConfig, OcrEngine},
};

const MAX_OCR_PAGES: usize = 32;
const SCAN_BUDGET: Duration = Duration::from_secs(60);
const MAX_PIXELS: u64 = 12_000_000;
use super::{BlockKind, MIN_SCAN_CHARACTERS, TextBlock};
const MAX_MODEL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DICTIONARY_BYTES: u64 = 128 * 1024;

pub(super) struct ScanOcr<'a> {
    path: &'a Path,
    engine: Option<Option<OcrEngine>>,
    remaining: usize,
    started: Instant,
}

pub(super) struct RecoveredPage {
    pub(super) text: String,
    pub(super) regions: Vec<TextBlock>,
    pub(super) chart: Vec<TextBlock>,
}

impl<'a> ScanOcr<'a> {
    pub(super) fn new(path: &'a Path) -> Self {
        Self {
            path,
            engine: None,
            remaining: MAX_OCR_PAGES,
            started: Instant::now(),
        }
    }

    pub(super) fn recover(
        &mut self,
        pdf: &PdfDocument,
        page: usize,
        native: &str,
        bytes_left: usize,
    ) -> Option<RecoveredPage> {
        if self.remaining == 0
            || self.started.elapsed() >= SCAN_BUDGET
            || !sparse(native)
            || matches!(self.engine, Some(None))
        {
            return None;
        }
        self.remaining -= 1;
        let images = pdf.page_image_handles(page).ok()?;
        let image = images
            .iter()
            .filter(|image| image.width >= 300 && image.height >= 200)
            .filter(|image| u64::from(image.width) * u64::from(image.height) <= MAX_PIXELS)
            .max_by_key(|image| u64::from(image.width) * u64::from(image.height))?;
        let engine = self
            .engine
            .get_or_insert_with(|| {
                #[cfg(feature = "ocr-bench")]
                let start = Instant::now();
                let loaded = load_engine(self.path);
                #[cfg(feature = "ocr-bench")]
                eprintln!("ocr_setup_us {}", start.elapsed().as_micros());
                loaded
            })
            .as_ref()?;
        let raster = image.decode().ok()?.to_dynamic_image().ok()?;
        #[cfg(feature = "ocr-bench")]
        let start = Instant::now();
        let result = engine.ocr_image(&raster).ok()?;
        #[cfg(feature = "ocr-bench")]
        eprintln!("ocr_image_us {} {}", page + 1, start.elapsed().as_micros());
        let recovered = result.text_in_reading_order();
        if recovered.len() > bytes_left || sparse(&recovered) {
            return None;
        }
        let mut regions: Vec<_> = result
            .spans
            .iter()
            .filter_map(|span| {
                let rect = span.bounding_rect();
                let bounds = bounded_pixels(
                    [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height],
                    raster.width(),
                    raster.height(),
                )?;
                let text = span.text.trim();
                (!text.is_empty()).then(|| TextBlock {
                    text: text.to_owned(),
                    kind: BlockKind::OcrRegion {
                        paint_order: image.paint_order,
                        bounds,
                    },
                })
            })
            .collect();
        regions.sort_by_key(|region| match region.kind {
            BlockKind::OcrRegion {
                bounds: [left, top, ..],
                ..
            } => (top.saturating_add(5) / 10, left, top),
            _ => (0, 0, 0),
        });
        // Keep the plain text when any box was dropped. This preserves indexed content.
        let text_bytes = regions.iter().map(|block| block.text.len()).sum::<usize>();
        if text_bytes.saturating_add(regions.len().saturating_sub(1)) != recovered.len() {
            regions.clear();
        }
        let rgb = raster.to_rgb8();
        let chart = super::chart::recover(
            &regions,
            raster.width(),
            raster.height(),
            |x, y| rgb.get_pixel_checked(x, y).map_or([0; 3], |pixel| pixel.0),
            |[left, top, right, bottom], numeric| {
                if left >= right
                    || top >= bottom
                    || right > raster.width()
                    || bottom > raster.height()
                {
                    return None;
                }
                let mut crop = raster.crop_imm(left, top, right - left, bottom - top);
                if numeric {
                    crop.invert();
                    crop = crop.adjust_contrast(42.0);
                }
                let result = engine.recognizer().recognize(&crop).ok()?;
                Some(result.text)
            },
        );
        Some(RecoveredPage {
            text: recovered,
            regions,
            chart,
        })
    }
}

fn bounded_pixels(rect: [f32; 4], width: u32, height: u32) -> Option<[u32; 4]> {
    if !rect.into_iter().all(f32::is_finite) {
        return None;
    }
    let [left, top, right, bottom] = rect;
    let bounds = [
        left.max(0.0) as u32,
        top.max(0.0) as u32,
        right.ceil() as u32,
        bottom.ceil() as u32,
    ];
    (bounds[0] < bounds[2] && bounds[1] < bounds[3] && bounds[2] <= width && bounds[3] <= height)
        .then_some(bounds)
}

fn sparse(text: &str) -> bool {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .take(MIN_SCAN_CHARACTERS)
        .count()
        < MIN_SCAN_CHARACTERS
}

fn load_engine(path: &Path) -> Option<OcrEngine> {
    let bounded_file = |name: &str, limit: u64| {
        let file = path.join(name);
        let info = file.metadata().ok()?;
        (info.is_file() && info.len() > 0 && info.len() <= limit).then_some(file)
    };
    let result = || {
        let detector = bounded_file("ch_PP-OCRv4_det_infer.onnx", MAX_MODEL_BYTES)?;
        let recognizer = bounded_file("en_PP-OCRv4_rec_infer.onnx", MAX_MODEL_BYTES)?;
        let dictionary = bounded_file("en_dict.txt", MAX_DICTIONARY_BYTES)?;
        let config = OcrConfig {
            #[cfg(feature = "ocr-ort")]
            num_threads: 2,
            det_resize_strategy: DetResizeStrategy::MaxSide { max_side: 640 },
            ..OcrConfig::default()
        };
        OcrEngine::new(detector, recognizer, dictionary, config).ok()
    };
    let engine = result();
    if engine.is_none() {
        tracing::warn!("Could not initialize the local OCR model");
    }
    engine
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_only_for_sparse_pages_and_missing_checkpoints_are_safe() {
        assert!(sparse("12"));
        assert!(!sparse(
            "The trial compared independently annotated expressions."
        ));
        assert!(load_engine(Path::new("missing-ocr-test-checkpoints")).is_none());
    }

    #[test]
    fn ocr_region_coordinates_stay_inside_the_original_raster() {
        assert_eq!(
            bounded_pixels([2.5, 3.0, 10.2, 12.0], 20, 20),
            Some([2, 3, 11, 12])
        );
        assert_eq!(bounded_pixels([2.0, 3.0, 25.0, 12.0], 20, 20), None);
        assert_eq!(bounded_pixels([f32::NAN, 0.0, 1.0, 1.0], 20, 20), None);
    }
}
