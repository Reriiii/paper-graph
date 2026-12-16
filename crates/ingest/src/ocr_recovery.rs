//! Durable progress for bounded OCR attempts on a stored PDF.

use std::{
    fs,
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use extract::{
    pdf::{ExtractError, ExtractedDocument, ExtractedPage, Limits},
    subprocess::extract_window_isolated,
};
use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::pipeline::{ExtractConfig, Extractor, StageError};

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    source: PathBuf,
    models: PathBuf,
    limits: Limits,
    next: usize,
    doc: ExtractedDocument,
}

pub(crate) fn path(dir: &Path, paper: domain::ids::PaperId) -> PathBuf {
    dir.join(format!("{paper}.ocr.json"))
}

pub(crate) fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn load(
    file: &Path,
    limits: &Limits,
    source: &Path,
    models: &Path,
) -> io::Result<Option<Checkpoint>> {
    let file = match fs::File::open(file) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let cap = limits
        .max_text_bytes
        .saturating_mul(2)
        .saturating_add(1024 * 1024);
    let mut bytes = Vec::new();
    file.take(cap.saturating_add(1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > cap {
        return Ok(None);
    }
    Ok(serde_json::from_slice::<Checkpoint>(&bytes)
        .ok()
        .filter(|saved| {
            saved.source == source
                && saved.models == models
                && saved.limits == *limits
                && saved.next <= saved.doc.pages.len()
                && valid(&saved.doc, limits)
        }))
}

fn valid(doc: &ExtractedDocument, limits: &Limits) -> bool {
    let blocks = doc.pages.iter().flat_map(|page| &page.blocks);
    doc.page_count as usize == doc.pages.len()
        && !doc.pages.is_empty()
        && doc.pages.len() <= limits.max_pages
        && doc
            .pages
            .iter()
            .zip(1..)
            .all(|(page, index)| page.number == index)
        && blocks.clone().count() <= 100_000
        && blocks
            .map(|block| block.text.len())
            .fold(0usize, usize::saturating_add)
            <= limits.max_text_bytes
}

fn save(file: &Path, checkpoint: &Checkpoint) -> io::Result<()> {
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("missing checkpoint directory"))?;
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    {
        let mut out = BufWriter::new(&mut temp);
        serde_json::to_writer(&mut out, checkpoint)?;
        out.flush()?;
    }
    temp.as_file().sync_all()?;
    temp.persist(file).map_err(|error| error.error)?;
    Ok(())
}

pub(crate) async fn recover(
    extractor: &dyn Extractor,
    config: &ExtractConfig,
    source: &Path,
    models: &Path,
    file: &Path,
    max_window: usize,
) -> Result<ExtractedDocument, StageError> {
    let started = Instant::now();
    let budget_error = || ExtractError::Timeout {
        secs: config.timeout.as_secs(),
    };
    let remaining = || {
        config
            .timeout
            .checked_sub(started.elapsed())
            .filter(|time| !time.is_zero())
            .ok_or_else(budget_error)
    };
    let owned = (
        file.to_owned(),
        config.limits.clone(),
        source.to_owned(),
        models.to_owned(),
    );
    let saved =
        tokio::task::spawn_blocking(move || load(&owned.0, &owned.1, &owned.2, &owned.3)).await??;
    let mut state = match saved {
        Some(saved) => saved,
        None => {
            let doc = match extractor.extract(config, source).await {
                Ok(doc) => doc,
                Err(ExtractError::NoText) => {
                    let probe = extractor
                        .extract_window(config, source, 1..=1, None, remaining()?)
                        .await?;
                    ExtractedDocument {
                        pages: (1..=probe.page_count)
                            .map(|number| ExtractedPage {
                                number,
                                blocks: vec![],
                            })
                            .collect(),
                        ..probe
                    }
                }
                Err(error) => return Err(error.into()),
            };
            Checkpoint {
                source: source.to_owned(),
                models: models.to_owned(),
                limits: config.limits.clone(),
                next: 0,
                doc,
            }
        }
    };
    let mut checkpoint_written = false;
    let mut batch = max_window.clamp(1, 8);
    while let Some(page) = state.doc.pages.get(state.next) {
        if !page.is_sparse() {
            state.next += 1;
            continue;
        }
        let first = page.number;
        let last = state
            .doc
            .pages
            .iter()
            .skip(state.next)
            .take(batch)
            .take_while(|p| p.is_sparse())
            .last()
            .map_or(first, |p| p.number);
        let window = match remaining() {
            Ok(time) => {
                // Leave time to retry a slow group individually. Never accept a
                // partial group after the worker's internal 60s scan budget.
                let time = if first == last {
                    time
                } else {
                    (time / 2).min(Duration::from_secs(50))
                };
                extractor
                    .extract_window(config, source, first..=last, Some(models), time)
                    .await
            }
            Err(error) => Err(error),
        };
        let window = match window {
            Err(ExtractError::Timeout { .. }) if first != last => {
                batch = 1;
                continue;
            }
            Err(ExtractError::Timeout { .. }) if checkpoint_written => {
                return Err(StageError::OcrPending);
            }
            result => result?,
        };
        if window.page_count != state.doc.page_count
            || window.pages.iter().map(|page| page.number).ne(first..=last)
        {
            return Err(ExtractError::Malformed.into());
        }
        for recovered in window.pages {
            *state
                .doc
                .pages
                .get_mut(state.next)
                .ok_or(ExtractError::Malformed)? = recovered;
            state.next += 1;
        }
        if !valid(&state.doc, &config.limits) {
            return Err(ExtractError::TextTooLarge.into());
        }
        let checkpoint_path = file.to_owned();
        state = tokio::task::spawn_blocking(move || {
            save(&checkpoint_path, &state)?;
            Ok::<_, io::Error>(state)
        })
        .await??;
        checkpoint_written = true;
    }
    if state.doc.pages.iter().all(ExtractedPage::is_sparse)
        && !state
            .doc
            .pages
            .iter()
            .flat_map(|page| &page.blocks)
            .any(|block| {
                block.kind == extract::pdf::BlockKind::ImageRegion
                    && domain::dto::image_region_order(&block.text).is_some()
            })
    {
        return Err(ExtractError::NoText.into());
    }
    state.doc.refresh_reference_start();
    Ok(state.doc)
}

/// Default window worker used by production extraction.
pub(crate) fn window<'a>(
    config: &'a ExtractConfig,
    path: &'a Path,
    pages: std::ops::RangeInclusive<u32>,
    models: Option<&'a Path>,
    timeout: std::time::Duration,
) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
    Box::pin(extract_window_isolated(
        config.command.program.clone(),
        path,
        &config.limits,
        timeout,
        pages,
        models,
    ))
}
