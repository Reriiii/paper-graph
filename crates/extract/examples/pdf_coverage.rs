//! Inspect native or OCR text coverage without running a model provider.

use std::{error::Error, path::Path, process::ExitCode, time::Duration};

use extract::{
    pdf::{Limits, OCR_ENABLED},
    subprocess::{extract_window_isolated, run_extract_child, run_extract_window_child},
    visual::export_visual_page,
};

type RunError = Box<dyn Error + Send + Sync>;

#[tokio::main]
async fn main() -> Result<(), RunError> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [cmd, pdf, page, output] = args.as_slice()
        && cmd == "visual"
    {
        use std::io::Write;
        let (manifest, bytes) =
            export_visual_page(Path::new(pdf), page.parse()?, &Limits::default())?;
        let mut file = std::fs::File::create_new(output)?;
        file.write_all(&bytes)?;
        println!("{}", serde_json::to_string_pretty(&manifest)?);
        return Ok(());
    }
    if let [
        cmd,
        pdf,
        file_flag,
        bytes,
        pages_flag,
        pages,
        text_flag,
        text,
    ] = args.as_slice()
        && cmd == "extract"
        && file_flag == "--max-file-bytes"
        && pages_flag == "--max-pages"
        && text_flag == "--max-text-bytes"
    {
        let limits = Limits {
            max_file_bytes: bytes.parse()?,
            max_pages: pages.parse()?,
            max_text_bytes: text.parse()?,
        };
        return worker_status(run_extract_child(
            Path::new(pdf),
            &limits,
            &mut std::io::stdout().lock(),
        ));
    }
    if let [
        cmd,
        first,
        last,
        models,
        pdf,
        file_flag,
        bytes,
        pages_flag,
        pages,
        text_flag,
        text,
    ] = args.as_slice()
        && cmd == "extract-window"
        && file_flag == "--max-file-bytes"
        && pages_flag == "--max-pages"
        && text_flag == "--max-text-bytes"
    {
        let limits = Limits {
            max_file_bytes: bytes.parse()?,
            max_pages: pages.parse()?,
            max_text_bytes: text.parse()?,
        };
        let status = run_extract_window_child(
            Path::new(pdf),
            &limits,
            model_path(models),
            first.parse()?..=last.parse()?,
            &mut std::io::stdout().lock(),
        );
        return worker_status(status);
    }

    let (pdf, first, last, models) = match args.as_slice() {
        [pdf, first, last] => (pdf, first, last, "-"),
        [pdf, first, last, models] => (pdf, first, last, models.as_str()),
        _ => return Err("usage: pdf_coverage PDF FIRST LAST [OCR_MODEL_DIR]".into()),
    };
    let ocr_requested = model_path(models).is_some();
    if ocr_requested && !OCR_ENABLED {
        return Err("build pdf_coverage with the extract ocr feature".into());
    }
    if let Some(models) = model_path(models) {
        for file in [
            "ch_PP-OCRv4_det_infer.onnx",
            "en_PP-OCRv4_rec_infer.onnx",
            "en_dict.txt",
        ] {
            if !models.join(file).is_file() {
                return Err(format!("missing OCR file {file}").into());
            }
        }
    }
    let document = extract_window_isolated(
        std::env::current_exe()?,
        Path::new(pdf),
        &Limits::default(),
        Duration::from_secs(120),
        first.parse()?..=last.parse()?,
        model_path(models),
    )
    .await?;

    let pages: Vec<_> = document
        .pages
        .into_iter()
        .map(|page| {
            let alphanumeric = page
                .blocks
                .iter()
                .flat_map(|block| block.text.chars())
                .filter(|c| c.is_alphanumeric())
                .count();
            serde_json::json!({
                "page": page.number,
                "blocks": page.blocks.len(),
                "alphanumeric": alphanumeric,
                "sparse": alphanumeric < 32
            })
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "document_page_count": document.page_count,
            "ocr_requested": ocr_requested,
            "pages": pages
        }))?
    );
    Ok(())
}

fn model_path(value: &str) -> Option<&Path> {
    (value != "-").then(|| Path::new(value))
}

fn worker_status(status: ExitCode) -> Result<(), RunError> {
    if status == ExitCode::SUCCESS {
        Ok(())
    } else {
        Err("could not write extraction response".into())
    }
}
