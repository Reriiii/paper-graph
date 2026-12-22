//! Public QASPER figures only. Each PNG gets its own synthetic page and citation.
use super::*;
use domain::{
    dto::{PAGE_SNAPSHOT_LABEL, visual_caption_key},
    error::AppError,
    ids::PaperId,
};
use futures::future::BoxFuture;
use notebook::visual::{ImageVerifier, inspect_with_hint};

pub(super) struct Figures {
    paper: PaperId,
    model: Arc<dyn LanguageModel>,
    assets: BTreeMap<u32, (PathBuf, String)>,
    parser: Option<Arc<Nvidia>>,
}

impl Figures {
    pub(super) fn attach(
        service: &mut AskService,
        paper: PaperId,
        key: &str,
        figures: &[Figure],
        doc: &mut ExtractedDocument,
        parser: Option<Arc<Nvidia>>,
    ) -> Result<BTreeMap<u32, String>, RunError> {
        if key.starts_with('.')
            || key.is_empty()
            || !key.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        {
            return Err("invalid paper ID".into());
        }
        let root = PathBuf::from("data/benchmarks/024-eval/test_figures_and_tables").join(key);
        let mut assets = BTreeMap::new();
        let mut labels = BTreeMap::new();
        if !root.try_exists()? {
            eprintln!("  no local figure directory");
            return Ok(labels);
        }
        if fs::symlink_metadata(&root)?.file_type().is_symlink() {
            return Err("invalid figure directory".into());
        }
        for figure in figures {
            if !figure.file.ends_with(".png")
                || !figure
                    .file
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
            {
                continue;
            }
            let path = root.join(&figure.file);
            if !path.try_exists()? {
                continue;
            }
            let mut words = figure.caption.split_whitespace();
            let Some(label) = words
                .next()
                .zip(words.next())
                .and_then(|(k, n)| visual_caption_key(k, n))
            else {
                continue;
            };
            let page = doc.page_count.checked_add(1).ok_or("too many figures")?;
            doc.page_count = page;
            doc.pages.push(ExtractedPage {
                number: page,
                blocks: vec![
                    TextBlock {
                        kind: BlockKind::Body,
                        text: figure.caption.clone(),
                    },
                    TextBlock {
                        kind: BlockKind::ImageRegion,
                        text: format!("{PAGE_SNAPSHOT_LABEL}\n{label}"),
                    },
                ],
            });
            labels.insert(page, format!("FLOAT SELECTED: {}", figure.caption));
            assets.insert(page, (path, label));
        }
        eprintln!("  available visuals {}", assets.len());
        if !assets.is_empty() {
            service.image_verifier = Some(Arc::new(Self {
                paper,
                model: service.model.clone(),
                assets,
                parser,
            }));
        }
        Ok(labels)
    }
}

impl ImageVerifier for Figures {
    fn inspect<'a>(
        &'a self,
        topic: TopicId,
        paper: PaperId,
        page: u32,
        _visual: domain::dto::PdfVisual,
        _property: notebook::visual::VisualProperty,
        question: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>, AppError>> {
        Box::pin(async move {
            let Some((path, _)) = self.assets.get(&page).filter(|_| paper == self.paper) else {
                return Ok(None);
            };
            let path = path.clone();
            let invalid = || AppError::ModelUnavailable {
                reason: "Invalid benchmark PNG.".into(),
            };
            let (image, bytes) = tokio::task::spawn_blocking(move || {
                use std::io::Read;
                if !fs::symlink_metadata(&path).ok()?.is_file() {
                    return None;
                }
                let mut bytes = Vec::new();
                fs::File::open(path)
                    .ok()?
                    .take(4 * 1024 * 1024 + 1)
                    .read_to_end(&mut bytes)
                    .ok()?;
                Some((extract::visual::inline_png(&bytes)?, bytes))
            })
            .await
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
            let hint = if let Some(parser) = &self.parser {
                eprintln!("  parse authorized benchmark page");
                match parser.parse_png(bytes).await {
                    Ok(text) => Some(text),
                    Err(_) => {
                        eprintln!("  parse unavailable, verify original pixels");
                        None
                    }
                }
            } else {
                None
            };
            inspect_with_hint(
                self.model.as_ref(),
                topic,
                &image,
                question,
                hint.as_deref(),
            )
            .await
        })
    }
}
