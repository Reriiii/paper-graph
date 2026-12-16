//! Single-use process for a timed, bounded comparison on public benchmark PDFs.
//! Invoke under a supervisor with a timeout and ORT_LOG=verbose for placement logs.

use std::{error::Error, path::Path};

use extract::pdf::{BlockKind, Limits, extract_pdf_window};
use ort::ep::{CUDA, cuda::ConvAlgorithmSearch};

fn selection(device: &str, last: &str) -> Result<(bool, u32), &'static str> {
    let cuda = match device {
        "cpu" => false,
        "cuda" => true,
        _ => return Err("expected cpu or cuda"),
    };
    let last = last.parse().map_err(|_| "invalid page number")?;
    if !(1..=4).contains(&last) {
        return Err("expected one to four pages");
    }
    Ok((cuda, last))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [device, library, models, pdf, last] = args.as_slice() else {
        return Err("usage: ocr_device cpu|cuda ORT_LIBRARY MODELS PDF LAST".into());
    };
    let (cuda, last) = selection(device, last)?;
    let mut env = ort::init_from(std::fs::canonicalize(library)?)?;
    if cuda {
        let provider = CUDA::default()
            .with_device_id(0)
            .with_tf32(false)
            .with_conv_algorithm_search(ConvAlgorithmSearch::Heuristic)
            .build()
            .error_on_failure();
        env = env.with_execution_providers([provider]);
    }
    if !env.commit() {
        return Err("ONNX Runtime was initialized before device selection".into());
    }
    let doc = extract_pdf_window(
        Path::new(pdf),
        &Limits::default(),
        Some(Path::new(models)),
        1..=last,
    )?;
    if doc.pages.iter().map(|p| p.number).ne(1..=last)
        || !doc
            .pages
            .iter()
            .flat_map(|p| &p.blocks)
            .any(|b| matches!(b.kind, BlockKind::OcrRegion { .. }))
    {
        return Err("incomplete window or absent OCR regions".into());
    }
    serde_json::to_writer(std::io::stdout().lock(), &doc.pages)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_implicit_fallback_and_out_of_range_windows() {
        assert_eq!(selection("cuda", "4"), Ok((true, 4)));
        assert_eq!(selection("cpu", "2"), Ok((false, 2)));
        assert!(selection("gpu", "4").is_err());
        for last in ["0", "5", "-1", "x"] {
            assert!(selection("cuda", last).is_err());
        }
    }
}
