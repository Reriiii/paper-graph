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
use super::MIN_SCAN_CHARACTERS;
const MAX_MODEL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_DICTIONARY_BYTES: u64 = 128 * 1024;

pub(super) struct ScanOcr<'a> {
    path: &'a Path,
    engine: Option<Option<OcrEngine>>,
    remaining: usize,
    started: Instant,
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
    ) -> Option<String> {
        if self.remaining == 0
            || self.started.elapsed() >= SCAN_BUDGET
            || !sparse(native)
            || matches!(self.engine, Some(None))
        {
            return None;
        }
        self.remaining -= 1;
        let images = pdf.extract_images(page).ok()?;
        let image = images
            .iter()
            .filter(|image| image.width() >= 300 && image.height() >= 200)
            .max_by_key(|image| u64::from(image.width()) * u64::from(image.height()))?;
        if u64::from(image.width()) * u64::from(image.height()) > MAX_PIXELS {
            return None;
        }
        let engine = self
            .engine
            .get_or_insert_with(|| load_engine(self.path))
            .as_ref()?;
        let image = image.to_dynamic_image().ok()?;
        let result = engine.ocr_image(&image).ok()?;
        let recovered = result.text_in_reading_order();
        if recovered.len() > bytes_left || sparse(&recovered) {
            return None;
        }
        Some(recovered)
    }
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
}
