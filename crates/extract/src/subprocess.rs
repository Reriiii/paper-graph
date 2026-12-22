//! Bounded JSON protocol for the isolated PDF extractor.

use std::{
    ffi::OsString,
    io::{self, Write},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    process::{ExitCode, Stdio},
    time::{Duration, Instant},
};

use domain::dto::PdfVisual;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time,
};

use crate::pdf::{
    ExtractError, ExtractedDocument, Limits, extract_pdf_window, extract_pdf_with_ocr,
};
use crate::preview::MAX_QUOTE_CHARS;
pub use crate::preview::run_preview_child;

static IMAGE_WORKERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// Write the canonical image data URL for one visual asset.
pub fn run_image_child(
    path: &Path,
    page: u32,
    visual: PdfVisual,
    limits: &Limits,
    out: &mut impl Write,
) -> ExitCode {
    match crate::visual::read_image_region(path, page, visual, limits) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(uri))
            if out
                .write_all(uri.as_bytes())
                .and_then(|()| out.flush())
                .is_ok() =>
        {
            ExitCode::SUCCESS
        }
        _ => ExitCode::FAILURE,
    }
}

/// Decode an embedded image or render one PDF page behind the process boundary.
pub async fn image_region_isolated(
    program: &Path,
    path: &Path,
    page: u32,
    visual: PdfVisual,
    limits: &Limits,
) -> Result<Option<String>, ExtractError> {
    let Ok(_permit) = IMAGE_WORKERS.try_acquire() else {
        return Ok(None);
    };
    let timeout = Duration::from_secs(15);
    let selector = match visual {
        PdfVisual::Embedded(order) => order.to_string(),
        PdfVisual::Page => "page".to_owned(),
    };
    let mut child = isolated_command(program)
        .arg("image-region")
        .arg(path)
        .arg(page.to_string())
        .arg(selector)
        .arg(limits.max_file_bytes.to_string())
        .arg(limits.max_pages.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ExtractError::Io)?;
    let stdout = child.stdout.take().ok_or(ExtractError::Crashed)?;
    let collect = async {
        let mut data = Vec::new();
        stdout
            .take(crate::visual::MAX_IMAGE_DATA_BYTES as u64 + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| ExtractError::Crashed)?;
        if data.len() > crate::visual::MAX_IMAGE_DATA_BYTES {
            return Err(ExtractError::Malformed);
        }
        let status = child.wait().await.map_err(|_| ExtractError::Crashed)?;
        if !status.success() {
            return Err(ExtractError::Crashed);
        }
        if data.is_empty() {
            return Ok(None);
        }
        let uri = String::from_utf8(data).map_err(|_| ExtractError::Malformed)?;
        let content = uri
            .strip_prefix("data:image/png;base64,")
            .or_else(|| uri.strip_prefix("data:image/jpeg;base64,"))
            .ok_or(ExtractError::Malformed)?;
        if content.is_empty()
            || !content
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
        {
            return Err(ExtractError::Malformed);
        }
        Ok(Some(uri))
    };
    let result = time::timeout(timeout, collect)
        .await
        .unwrap_or(Err(ExtractError::Timeout {
            secs: timeout.as_secs(),
        }));
    if result.is_err() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

fn isolated_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    command.env_clear().kill_on_drop(true);
    // Windows needs its system directory to load runtime libraries.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", root);
    }
    command
}

// Serde's Result representation already provides the Ok/Err envelope.
type ChildOutput = Result<ExtractedDocument, ExtractError>;

/// Write one response. PDF failures travel in JSON, transport failures in the exit code.
pub fn run_extract_child(path: &Path, limits: &Limits, out: &mut impl Write) -> ExitCode {
    run_extract_child_with_ocr(path, limits, None, out)
}

/// Write one isolated extraction response with an optional local OCR model directory.
pub fn run_extract_child_with_ocr(
    path: &Path,
    limits: &Limits,
    model_dir: Option<&Path>,
    out: &mut impl Write,
) -> ExitCode {
    write_result(extract_pdf_with_ocr(path, limits, model_dir), out)
}

/// Write one isolated response for an inclusive, one-based window.
pub fn run_extract_window_child(
    path: &Path,
    limits: &Limits,
    model_dir: Option<&Path>,
    window: RangeInclusive<u32>,
    out: &mut impl Write,
) -> ExitCode {
    write_result(extract_pdf_window(path, limits, model_dir, window), out)
}

fn write_result(result: ChildOutput, out: &mut impl Write) -> ExitCode {
    if serde_json::to_writer(&mut *out, &result).is_ok() && out.flush().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Executable and arguments preceding the PDF path.
#[derive(Clone)]
pub struct ChildCommand {
    /// Path to the executable.
    pub program: PathBuf,
    /// Subcommand or test helper arguments.
    pub leading_args: Vec<OsString>,
}

impl ChildCommand {
    /// Reinvoke the running server using its hidden extraction command.
    pub fn current() -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            leading_args: vec!["extract".into()],
        })
    }
}

/// Keep the native extraction available if optional OCR exceeds the remaining budget or fails.
pub async fn extract_with_scan_recovery(
    command: ChildCommand,
    scan_command: Option<ChildCommand>,
    path: &Path,
    limits: &Limits,
    timeout: Duration,
) -> ChildOutput {
    let start = Instant::now();
    let native = extract_isolated(command, path, limits, timeout).await;
    let Some(scan_command) = scan_command else {
        return native;
    };
    let needs_scan = match &native {
        Ok(document) => document
            .pages
            .iter()
            .any(crate::pdf::ExtractedPage::is_sparse),
        Err(ExtractError::NoText) => true,
        Err(_) => false,
    };
    let remaining = timeout.saturating_sub(start.elapsed());
    if !needs_scan || remaining.is_zero() {
        return native;
    }
    match extract_isolated(scan_command, path, limits, remaining).await {
        Ok(document) => Ok(document),
        Err(_) => native,
    }
}

/// Extract one PDF with a deadline and a separate budget for the JSON envelope.
/// Oversized responses are malformed protocol data, distinct from a PDF text limit.
pub async fn extract_isolated(
    cmd: ChildCommand,
    path: &Path,
    limits: &Limits,
    timeout: Duration,
) -> ChildOutput {
    extract_selected(cmd, path, limits, timeout, None).await
}

/// Run the window worker with the same deadline and output limits as full extraction.
/// The command must be an executable that supports the extract-window subcommand.
pub async fn extract_window_isolated(
    program: PathBuf,
    path: &Path,
    limits: &Limits,
    timeout: Duration,
    window: RangeInclusive<u32>,
    model_dir: Option<&Path>,
) -> ChildOutput {
    if *window.start() == 0 || window.is_empty() || window.end() - window.start() >= 8 {
        return Err(ExtractError::InvalidPageWindow);
    }
    let cmd = ChildCommand {
        program,
        leading_args: vec![
            "extract-window".into(),
            window.start().to_string().into(),
            window.end().to_string().into(),
            model_dir.map_or_else(|| "-".into(), |path| path.as_os_str().to_owned()),
        ],
    };
    extract_selected(cmd, path, limits, timeout, Some(window)).await
}

// The child may also emit parser messages containing document text. Only
// accept the fixed numeric diagnostic, never forward raw stderr.
fn layout_counts(line: &str) -> Option<[u32; 6]> {
    let mut words = line.strip_prefix("pg-layout ")?.split_ascii_whitespace();
    let mut counts = [0; 6];
    for value in &mut counts {
        *value = words.next()?.parse().ok()?;
    }
    words.next().is_none().then_some(counts)
}

async fn extract_selected(
    cmd: ChildCommand,
    path: &Path,
    limits: &Limits,
    timeout: Duration,
    window: Option<RangeInclusive<u32>>,
) -> ChildOutput {
    let start = Instant::now();
    let mut command = isolated_command(cmd.program);
    if tracing::enabled!(tracing::Level::DEBUG) {
        command.env("PG_LAYOUT_COUNTS", "1");
    }
    command
        .args(cmd.leading_args)
        .arg(path)
        .arg("--max-file-bytes")
        .arg(limits.max_file_bytes.to_string())
        .arg("--max-pages")
        .arg(limits.max_pages.to_string())
        .arg("--max-text-bytes")
        .arg(limits.max_text_bytes.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|_| ExtractError::Io)?;
    let stdout = child.stdout.take().ok_or(ExtractError::Crashed)?;
    let stderr = child.stderr.take().ok_or(ExtractError::Crashed)?;
    let cap = limits
        .max_text_bytes
        .saturating_mul(2)
        .saturating_add(1024 * 1024);
    let read_response = async {
        let mut bytes = Vec::new();
        stdout
            .take(cap.saturating_add(1) as u64)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| ExtractError::Crashed)?;
        if bytes.len() > cap {
            return Err(ExtractError::Malformed);
        }
        Ok(bytes)
    };
    let drain_errors = async {
        let mut prefix = Vec::new();
        let mut reader = stderr.take(64 * 1024);
        reader
            .read_to_end(&mut prefix)
            .await
            .map_err(|_| ExtractError::Crashed)?;
        // Keep document fragments out of logs. Drain excess without storing it.
        if !prefix.is_empty() {
            tracing::debug!(bytes = prefix.len(), "Extractor wrote diagnostics");
            for [page, captions, grids, regular, positioned, series] in
                String::from_utf8_lossy(&prefix)
                    .lines()
                    .filter_map(layout_counts)
            {
                tracing::debug!(
                    page,
                    captions,
                    grids,
                    regular,
                    positioned,
                    series,
                    ambiguous = captions > 1 || grids > 1,
                    no_grid = captions > 0 && grids == 0,
                    rejected_grid = grids > 0 && regular == 0,
                    "PDF layout"
                );
            }
        }
        tokio::io::copy(&mut reader.into_inner(), &mut tokio::io::sink())
            .await
            .map_err(|_| ExtractError::Crashed)
    };
    let collect = async {
        let wait = async { child.wait().await.map_err(|_| ExtractError::Crashed) };
        tokio::try_join!(read_response, drain_errors, wait)
    };
    let result = time::timeout(timeout.saturating_sub(start.elapsed()), collect)
        .await
        .unwrap_or(Err(ExtractError::Timeout {
            secs: timeout.as_secs(),
        }));
    let (bytes, _, status) = match result {
        Ok(output) => output,
        Err(error) => {
            // The child may already have exited. Always wait to reap it.
            let _ = child.start_kill();
            let _ = child.wait().await;
            return Err(error);
        }
    };
    if !status.success() || bytes.is_empty() {
        return Err(ExtractError::Crashed);
    }
    // Decoding a full envelope can occupy a runtime thread for a long time.
    let limits = limits.clone();
    tokio::task::spawn_blocking(move || decode_response(&bytes, &limits, window))
        .await
        .map_err(|_| ExtractError::Crashed)?
}

/// Pass a saved excerpt to the worker over stdin. Empty output means no unique match.
pub async fn preview_isolated(
    path: &Path,
    page: usize,
    passage: &str,
    limits: &Limits,
    timeout: Duration,
) -> Result<Option<Vec<u8>>, ExtractError> {
    let quote: String = passage.chars().take(MAX_QUOTE_CHARS).collect();
    let mut child = isolated_command(std::env::current_exe().map_err(|_| ExtractError::Io)?)
        .arg("preview-pdf")
        .arg(path)
        .arg(page.to_string())
        .arg(limits.max_file_bytes.to_string())
        .arg(limits.max_pages.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ExtractError::Io)?;
    let mut stdin = child.stdin.take().ok_or(ExtractError::Crashed)?;
    let stdout = child.stdout.take().ok_or(ExtractError::Crashed)?;
    let cap = limits.max_file_bytes.saturating_add(1024 * 1024);
    let collect = async {
        let send = async {
            stdin
                .write_all(quote.as_bytes())
                .await
                .map_err(|_| ExtractError::Crashed)?;
            drop(stdin);
            Ok(())
        };
        let read = async {
            let mut bytes = Vec::new();
            stdout
                .take(cap.saturating_add(1))
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| ExtractError::Crashed)?;
            if bytes.len() as u64 > cap {
                return Err(ExtractError::Malformed);
            }
            Ok(bytes)
        };
        let wait = async { child.wait().await.map_err(|_| ExtractError::Crashed) };
        tokio::try_join!(send, read, wait)
    };
    match time::timeout(timeout, collect).await {
        Ok(Ok(((), bytes, status))) if status.success() => Ok((!bytes.is_empty()).then_some(bytes)),
        outcome => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            match outcome {
                Err(_) => Err(ExtractError::Timeout {
                    secs: timeout.as_secs(),
                }),
                Ok(Err(error)) => Err(error),
                Ok(Ok(_)) => Err(ExtractError::Crashed),
            }
        }
    }
}

fn decode_response(
    bytes: &[u8],
    limits: &Limits,
    window: Option<RangeInclusive<u32>>,
) -> ChildOutput {
    let doc =
        serde_json::from_slice::<ChildOutput>(bytes).map_err(|_| ExtractError::Malformed)??;
    let expected = window.map_or(1..=doc.page_count, |range| {
        *range.start()..=(*range.end()).min(doc.page_count)
    });
    if usize::try_from(doc.page_count).map_or(true, |total| total > limits.max_pages)
        || doc.pages.iter().map(|page| page.number).ne(expected)
    {
        return Err(ExtractError::Malformed);
    }
    let mut remaining = limits.max_text_bytes;
    for (index, block) in doc.pages.iter().flat_map(|page| &page.blocks).enumerate() {
        if index >= crate::pdf::MAX_BLOCKS {
            return Err(ExtractError::TextTooLarge);
        }
        remaining = remaining
            .checked_sub(block.text.len())
            .ok_or(ExtractError::TextTooLarge)?;
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_diagnostics_reject_document_fragments() {
        assert_eq!(
            layout_counts("pg-layout 2 1 0 0 4 0"),
            Some([2, 1, 0, 0, 4, 0])
        );
        for line in [
            "pg-layout 1 2 3 4 5 6 private",
            "pg-layout 1 2 caption 4 5 6",
            "1 2 3 4 5 6",
        ] {
            assert!(layout_counts(line).is_none());
        }
    }

    #[test]
    fn envelope_overhead_is_not_extra_page_or_text_budget() {
        let bytes = br#"{"Ok":{"page_count":1,"pages":[{"number":1,"blocks":[{"kind":"Body","text":"abcd"}]}]}}"#;
        let mut limits = Limits {
            max_text_bytes: 3,
            ..Limits::default()
        };
        assert_eq!(
            decode_response(bytes, &limits, None),
            Err(ExtractError::TextTooLarge)
        );
        limits.max_pages = 0;
        assert_eq!(
            decode_response(bytes, &limits, None),
            Err(ExtractError::Malformed)
        );
    }

    #[test]
    fn window_envelope_requires_exact_original_page_numbers() {
        let bytes = br#"{"Ok":{"page_count":3,"pages":[{"number":2,"blocks":[]},{"number":3,"blocks":[]}]}}"#;
        let limits = Limits::default();
        assert!(decode_response(bytes, &limits, Some(2..=4)).is_ok());
        assert_eq!(
            decode_response(bytes, &limits, Some(1..=2)),
            Err(ExtractError::Malformed)
        );
        assert_eq!(
            decode_response(bytes, &limits, None),
            Err(ExtractError::Malformed)
        );
    }
}
