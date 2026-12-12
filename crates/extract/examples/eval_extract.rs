//! Compare pdf_oxide reading order on local PDFs, one mode per run.

#![forbid(unsafe_code)]

use std::env;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use pdf_oxide::PdfDocument;
use pdf_oxide::converters::{ConversionOptions, ReadingOrderMode};
use pdf_oxide::error::{Error, Result};

const MAX_FILE_BYTES: u64 = 50_000_000;
const MAX_PAGES: usize = 500;
const MAX_TEXT_BYTES: usize = 50_000_000;
const USAGE: &str = "Usage: cargo run -p extract --example eval_extract -- \
    [--mode default|xy-cut] [--max-chars N] [--] PDF...";

#[derive(Default)]
enum Mode {
    #[default]
    ExtractText,
    XyCut,
}

impl Mode {
    fn name(&self) -> &'static str {
        match self {
            Self::XyCut => "xy-cut",
            Self::ExtractText => "default",
        }
    }
}

#[derive(Default)]
struct Args {
    mode: Mode,
    max_chars: Option<usize>,
    paths: Vec<PathBuf>,
}

impl Args {
    fn parse() -> std::result::Result<Self, &'static str> {
        let mut args = env::args_os().skip(1);
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--mode") => {
                    options.mode = match args.next().as_deref().and_then(|arg| arg.to_str()) {
                        Some("xy-cut") => Mode::XyCut,
                        Some("default") => Mode::ExtractText,
                        _ => return Err("--mode requires xy-cut or default"),
                    };
                }
                Some("--max-chars") => {
                    options.max_chars = Some(
                        args.next()
                            .as_deref()
                            .and_then(|arg| arg.to_str())
                            .and_then(|arg| arg.parse().ok())
                            .ok_or("--max-chars requires a nonnegative integer")?,
                    );
                }
                Some("--") => {
                    options.paths.extend(args.map(PathBuf::from));
                    break;
                }
                Some(flag) if flag.starts_with('-') => return Err("unknown option"),
                _ => options.paths.push(PathBuf::from(arg)),
            }
        }
        if options.paths.is_empty() {
            return Err("provide at least one PDF path");
        }
        Ok(options)
    }
}

fn main() -> ExitCode {
    let args = match Args::parse() {
        Ok(args) => args,
        Err(error) => {
            let _ = writeln!(io::stderr(), "{error}\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut status = ExitCode::SUCCESS;
    let mut output = io::stdout().lock();
    for path in &args.paths {
        let start = Instant::now();
        if let Err(error) = evaluate(path, &args, &mut output, start) {
            let _ = writeln!(
                io::stderr(),
                "{} ({} ms): {}",
                path.display(),
                start.elapsed().as_millis(),
                error.to_string().escape_debug(),
            );
            status = ExitCode::FAILURE;
        }
    }
    status
}

fn evaluate(path: &Path, args: &Args, output: &mut impl Write, start: Instant) -> Result<()> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::InvalidOperation("file exceeds 50 MB".into()));
    }

    let document = PdfDocument::from_bytes(bytes)?;
    let page_count = document.page_count()?;
    if !(1..=MAX_PAGES).contains(&page_count) {
        return Err(Error::InvalidOperation(format!(
            "expected 1 to {MAX_PAGES} pages, found {page_count}"
        )));
    }
    let encrypted = document.is_encrypted();
    if encrypted && !document.is_authenticated() {
        return Err(Error::EncryptedPdf);
    }

    let options = ConversionOptions {
        reading_order_mode: ReadingOrderMode::ColumnAware,
        ..ConversionOptions::default()
    };
    let mut pages = Vec::with_capacity(page_count);
    let mut text_bytes = 0_usize;
    for page in 0..page_count {
        let text = match args.mode {
            Mode::ExtractText => document.extract_text(page)?,
            Mode::XyCut => document.to_plain_text(page, &options)?,
        };
        text_bytes = text_bytes.saturating_add(text.len());
        if text_bytes > MAX_TEXT_BYTES {
            return Err(Error::InvalidOperation(
                "extracted text exceeds 50 MB".into(),
            ));
        }
        pages.push(text);
    }

    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    writeln!(
        output,
        "=== {} | {page_count} pages | {} ms | mode={} | encrypted={encrypted} ===",
        name.escape_debug(),
        start.elapsed().as_millis(),
        args.mode.name(),
    )?;
    for (page, text) in pages.iter().enumerate() {
        writeln!(output, "--- Page {} ---", page + 1)?;
        write_text(output, text, args.max_chars)?;
    }
    write_references(output, &pages, args.max_chars)?;
    Ok(())
}

fn write_text(output: &mut impl Write, text: &str, max_chars: Option<usize>) -> io::Result<()> {
    let mut chars = text
        .chars()
        .filter(|&ch| !ch.is_control() || matches!(ch, '\n' | '\t'));
    let preview: String = chars
        .by_ref()
        .take(max_chars.unwrap_or(usize::MAX))
        .collect();
    writeln!(output, "{preview}")?;
    if chars.next().is_some() {
        writeln!(output, "[truncated]")?;
    }
    Ok(())
}

fn is_reference_heading(line: &str) -> bool {
    let heading = line
        .trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.' || ch.is_whitespace())
        .trim_end_matches([' ', '\t', ':']);
    heading.eq_ignore_ascii_case("References") || heading.eq_ignore_ascii_case("Bibliography")
}

fn is_appendix_heading(line: &str) -> bool {
    let line = line.trim();
    line == "Appendix" || line.starts_with("Appendix ") || line.starts_with("A. ")
}

fn write_references(
    output: &mut impl Write,
    pages: &[String],
    max_chars: Option<usize>,
) -> io::Result<()> {
    let heading = pages.iter().enumerate().rev().find_map(|(page, text)| {
        text.lines()
            .enumerate()
            .filter(|&(_, line)| is_reference_heading(line))
            .last()
            .map(|(line, _)| (page, line))
    });
    let Some((first_page, heading_line)) = heading else {
        return writeln!(output, "--- References: no heading found ---");
    };

    let mut numbered = 0;
    let mut author_year = 0;
    let mut sections = Vec::new();
    let mut last_entry_page = None;
    for (page, text) in pages.iter().enumerate().skip(first_page) {
        let skip = if page == first_page {
            heading_line + 1
        } else {
            0
        };
        let mut section = String::new();
        let mut appendix = false;
        let entries_before_page = numbered + author_year;
        for line in text.lines().skip(skip) {
            if is_appendix_heading(line) {
                appendix = true;
                break;
            }
            if let Some((number, _)) = line
                .trim_start()
                .strip_prefix('[')
                .and_then(|line| line.split_once(']'))
                && number.trim().parse::<usize>().is_ok()
            {
                numbered += 1;
            }
            // Unnumbered author-year entries often end the author list with "2018.".
            author_year += line
                .split_whitespace()
                .filter(|word| {
                    word.strip_suffix('.')
                        .and_then(|year| year.parse::<u16>().ok())
                        .is_some_and(|year| (1800..2100).contains(&year))
                })
                .count();
            section.push_str(line);
            section.push('\n');
        }
        sections.push((page, section));
        if numbered + author_year > entries_before_page {
            last_entry_page = Some(page);
        }
        if appendix {
            break;
        }
    }

    let entries = if numbered == 0 { author_year } else { numbered };
    writeln!(
        output,
        "--- References: page {}, {entries} estimated entries ---",
        first_page + 1
    )?;
    // Some papers end with unheaded figure pages after the bibliography.
    for (page, section) in sections {
        if last_entry_page.is_some_and(|last| page > last) {
            break;
        }
        if !section.trim().is_empty() {
            writeln!(output, "--- Reference text, page {} ---", page + 1)?;
            write_text(output, &section, max_chars)?;
        }
    }
    Ok(())
}
