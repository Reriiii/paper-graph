#[cfg(not(feature = "ssr"))]
fn main() {}

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> std::process::ExitCode {
    startup::run().await
}

#[cfg(feature = "ssr")]
mod startup {
    use std::{
        ffi::OsString,
        net::{Ipv4Addr, SocketAddr},
        path::PathBuf,
        process::ExitCode,
        sync::Arc,
    };

    use domain::settings::Settings;
    use extract::{
        pdf::Limits,
        subprocess::{
            run_extract_child_with_ocr, run_extract_window_child, run_image_child,
            run_preview_child,
        },
    };
    use ingest::import::Importer;
    use leptos::config::get_configuration;
    use llm::{
        local::LocalLlama,
        metered::{Metered, Pricing},
        openai::{OpenAi, install_crypto_provider},
        traits::{Embedder, LanguageModel},
    };
    use paper_graph_web::{
        config,
        server::{AppState, StoreScholarCache, StoreUsageSink, build_router},
    };
    use scholar::{
        ReqwestFetch, ScholarlySource, arxiv::ArxivClient, crossref::CrossrefClient,
        download::PdfDownloader, openalex::OpenAlexClient,
    };
    use store::{db::Db, files::FileStore, scholar_cache::ScholarCacheRepo, usage::UsageRepo};
    use tokio::net::TcpListener;
    use tokio::sync::{broadcast, oneshot};
    use tracing_subscriber::{EnvFilter, filter::filter_fn, prelude::*};

    const USAGE: &str = "Usage: paper-graph [serve] [--data-dir <path>]\n       paper-graph restore-appendix <paper-id> [--data-dir <path>]\n       paper-graph --help | --version";

    #[derive(Debug, PartialEq, Eq)]
    enum Command {
        Serve(Option<PathBuf>),
        Help,
        Version,
        Extract(PathBuf, Limits),
        ExtractOcr(PathBuf, Limits, PathBuf),
        ExtractWindow(
            PathBuf,
            Limits,
            Option<PathBuf>,
            std::ops::RangeInclusive<u32>,
        ),
        PreviewPdf(PathBuf, usize, Limits),
        ImageRegion(PathBuf, u32, domain::dto::PdfVisual, Limits),
        RestoreAppendix(domain::ids::PaperId, Option<PathBuf>),
    }

    fn positive(value: &OsString) -> Option<u64> {
        let digits = value.to_str()?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse().ok().filter(|&n| n > 0)
    }

    fn extract_limits(args: &[OsString]) -> Option<Limits> {
        match args {
            [] => Some(Limits::default()),
            [size, bytes, pages, count, text, budget]
                if size == "--max-file-bytes"
                    && pages == "--max-pages"
                    && text == "--max-text-bytes" =>
            {
                Some(Limits {
                    max_file_bytes: positive(bytes)?,
                    max_pages: positive(count)?.try_into().ok()?,
                    max_text_bytes: positive(budget)?.try_into().ok()?,
                })
            }
            _ => None,
        }
    }

    fn parse(args: &[OsString]) -> Option<Command> {
        let is_path =
            |value: &OsString| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"-");
        let args = match args {
            [cmd, first, last, models, file, rest @ ..]
                if cmd == "extract-window" && is_path(file) =>
            {
                let models = if models == "-" {
                    None
                } else if is_path(models) {
                    Some(models.into())
                } else {
                    return None;
                };
                return Some(Command::ExtractWindow(
                    file.into(),
                    extract_limits(rest)?,
                    models,
                    positive(first)?.try_into().ok()?..=positive(last)?.try_into().ok()?,
                ));
            }
            [cmd, paper, rest @ ..] if cmd == "restore-appendix" => {
                let paper = domain::ids::PaperId::new(positive(paper)?.try_into().ok()?);
                let dir = match rest {
                    [] => None,
                    [flag, path] if flag == "--data-dir" && is_path(path) => Some(path.into()),
                    _ => return None,
                };
                return Some(Command::RestoreAppendix(paper, dir));
            }
            [cmd, file, page, order, bytes, pages] if cmd == "image-region" && is_path(file) => {
                return Some(Command::ImageRegion(
                    file.into(),
                    positive(page)?.try_into().ok()?,
                    if order == "page" {
                        domain::dto::PdfVisual::Page
                    } else {
                        domain::dto::PdfVisual::Embedded(order.to_str()?.parse().ok()?)
                    },
                    Limits {
                        max_file_bytes: positive(bytes)?,
                        max_pages: positive(pages)?.try_into().ok()?,
                        ..Limits::default()
                    },
                ));
            }
            [cmd, file, page, bytes, pages] if cmd == "preview-pdf" && is_path(file) => {
                let limits = Limits {
                    max_file_bytes: positive(bytes)?,
                    max_pages: positive(pages)?.try_into().ok()?,
                    ..Limits::default()
                };
                return Some(Command::PreviewPdf(
                    file.into(),
                    positive(page)?.try_into().ok()?,
                    limits,
                ));
            }
            [cmd, file, rest @ ..] if cmd == "extract" && is_path(file) => {
                return Some(Command::Extract(file.into(), extract_limits(rest)?));
            }
            [cmd, model_dir, file, rest @ ..]
                if cmd == "extract-ocr" && is_path(model_dir) && is_path(file) =>
            {
                return Some(Command::ExtractOcr(
                    file.into(),
                    extract_limits(rest)?,
                    model_dir.into(),
                ));
            }
            [cmd, rest @ ..] if cmd == "serve" => rest,
            other => other,
        };
        match args {
            [] => Some(Command::Serve(None)),
            [flag] if flag == "--help" => Some(Command::Help),
            [flag] if flag == "--version" => Some(Command::Version),
            [flag, dir] if flag == "--data-dir" && is_path(dir) => {
                Some(Command::Serve(Some(dir.into())))
            }
            _ => None,
        }
    }

    pub(super) async fn run() -> ExitCode {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        match parse(&args) {
            Some(Command::Help) => println!("{USAGE}"),
            Some(Command::Version) => println!("paper-graph {}", env!("CARGO_PKG_VERSION")),
            Some(Command::RestoreAppendix(paper, dir)) => {
                match restore_appendix(paper, dir).await {
                    Ok(count) => {
                        println!("Restored {count} searchable passages for paper {paper}.")
                    }
                    Err(error) => {
                        eprintln!("paper-graph: {error}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            Some(Command::Serve(dir)) => {
                if let Err(error) = serve(dir).await {
                    eprintln!("paper-graph: {error}");
                    return ExitCode::FAILURE;
                }
            }
            Some(Command::Extract(path, limits)) => {
                return run_extract_child_with_ocr(
                    &path,
                    &limits,
                    None,
                    &mut std::io::stdout().lock(),
                );
            }
            Some(Command::ExtractOcr(path, limits, models)) => {
                return run_extract_child_with_ocr(
                    &path,
                    &limits,
                    Some(&models),
                    &mut std::io::stdout().lock(),
                );
            }
            Some(Command::ExtractWindow(path, limits, models, pages)) => {
                return run_extract_window_child(
                    &path,
                    &limits,
                    models.as_deref(),
                    pages,
                    &mut std::io::stdout().lock(),
                );
            }
            Some(Command::PreviewPdf(path, page, limits)) => {
                return run_preview_child(
                    &path,
                    page,
                    &limits,
                    std::io::stdin().lock(),
                    std::io::stdout().lock(),
                );
            }
            Some(Command::ImageRegion(path, page, order, limits)) => {
                return run_image_child(&path, page, order, &limits, &mut std::io::stdout().lock());
            }
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
        ExitCode::SUCCESS
    }

    async fn restore_appendix(
        paper: domain::ids::PaperId,
        data_dir: Option<PathBuf>,
    ) -> Result<usize, Box<dyn std::error::Error>> {
        use std::io::Read;

        let config = config::load(data_dir)?;
        let path = config
            .data_dir
            .join("extracted")
            .join(format!("{paper}.json"));
        let cap = Limits::default()
            .max_text_bytes
            .saturating_mul(2)
            .saturating_add(1024 * 1024);
        let mut text = Vec::new();
        std::fs::File::open(path)?
            .take(cap.saturating_add(1) as u64)
            .read_to_end(&mut text)?;
        if text.len() > cap {
            return Err("Extracted paper exceeds the repair size limit.".into());
        }
        let doc =
            serde_json::from_slice(&text).map_err(|_| "Could not read the extracted paper.")?;
        let Some((start, heading)) = ingest::chunk::body_after_references(&doc) else {
            return Ok(0);
        };
        let path = config.data_dir.join("paper-graph.db");
        if !path.is_file() {
            return Err("Workspace database is missing.".into());
        }
        let db = Db::open(&path)?;
        Ok(store::passages::PassageRepo::new(db)
            .restore_appendix(paper, start, heading.to_owned())
            .await?)
    }

    fn portable_site(exe: &std::path::Path) -> std::io::Result<Option<PathBuf>> {
        let site = exe.with_file_name("site");
        if !site.try_exists()? {
            return Ok(None);
        }
        for ext in ["css", "js", "wasm"] {
            let file = site.join("pkg").join(format!("paper-graph.{ext}"));
            if !file.is_file() {
                return Err(std::io::Error::other(format!(
                    "Missing {}. Extract the entire Paper Graph folder.",
                    file.display()
                )));
            }
        }
        Ok(Some(site))
    }

    async fn serve(data_dir: Option<PathBuf>) -> Result<(), Box<dyn std::error::Error>> {
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info"))
            .add_directive("async_openai=off".parse()?);
        // The SDK can log raw SSE bodies. Block even more specific RUST_LOG overrides.
        tracing_subscriber::registry()
            .with(filter)
            .with(filter_fn(|meta| !meta.target().starts_with("async_openai")))
            .with(tracing_subscriber::fmt::layer())
            .try_init()?;

        let mut leptos_options = get_configuration(None)?.leptos_options;
        if std::env::var_os("LEPTOS_SITE_ROOT").is_none()
            && let Some(site) = portable_site(&std::env::current_exe()?)?
        {
            leptos_options.site_root = site.to_string_lossy().into_owned().into();
            leptos_options.output_name = "paper-graph".into();
        }
        let config::LoadedConfig {
            settings,
            data_dir,
            warnings,
            secrets,
            config_path,
            ..
        } = config::load(data_dir)?;
        tracing::info!(path=%config_path.display(),"Loaded notebook settings");
        for warning in warnings {
            tracing::warn!("{warning}");
        }
        install_crypto_provider()?;
        tokio::fs::create_dir_all(data_dir.join("files")).await?;
        tokio::fs::create_dir_all(data_dir.join("tmp")).await?;
        let db = Db::open(&data_dir.join("paper-graph.db"))?;
        let sink = Arc::new(StoreUsageSink::new(UsageRepo::new(db.clone())));
        let api_key = secrets.model_key(&settings.models);
        let pricing = Pricing::from(&settings);
        let model_key_configured = api_key.is_some();
        let (model, embedder): (Arc<dyn LanguageModel>, Arc<dyn Embedder>) =
            if settings.models.is_local() {
                let embedder: Arc<dyn Embedder> = match settings.models.local_embedding_port {
                    Some(port) => Arc::new(LocalLlama::new(port)?),
                    None => Arc::new(OpenAi::new(None)),
                };
                (
                    Arc::new(LocalLlama::new(settings.models.local_port)?),
                    embedder,
                )
            } else if settings.models.is_nvidia() {
                let mut hosted = llm::nvidia::Nvidia::new(api_key)?;
                hosted.configure_chat(&secrets.chat);
                if settings.models.free_only {
                    hosted.enable_free_only();
                }
                let client = Arc::new(Metered::new(hosted, sink.clone(), pricing.clone()));
                let embedder = Arc::new(llm::bge::HostedRetrieval {
                    nvidia: client.clone(),
                    bge_cohere: Arc::new(Metered::new(
                        llm::bge::BgeCohere::new(secrets.cohere_api_key())?,
                        sink,
                        pricing.clone(),
                    )),
                });
                (client, embedder)
            } else {
                let client = Arc::new(Metered::new(
                    OpenAi::new(api_key.map(str::to_owned)),
                    sink,
                    pricing.clone(),
                ));
                let embedder: Arc<dyn Embedder> = if model_key_configured {
                    client.clone()
                } else {
                    Arc::new(OpenAi::new(None))
                };
                (client, embedder)
            };

        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, u16::try_from(settings.server.port)?));
        leptos_options.site_addr = address;
        let fetch = Arc::new(ReqwestFetch::new()?);
        let cache = Arc::new(StoreScholarCache(ScholarCacheRepo::new(db.clone())));
        let mut sources: Vec<Arc<dyn ScholarlySource>> =
            vec![Arc::new(ArxivClient::new(fetch.clone(), cache.clone()))];
        // A disabled provider reports Unavailable even for unknown identifiers.
        if let Some(key) = secrets.openalex_api_key() {
            sources.push(Arc::new(OpenAlexClient::new(
                fetch.clone(),
                cache.clone(),
                Some(key.to_owned()),
            )));
        }
        sources.push(Arc::new(CrossrefClient::new(
            fetch,
            cache,
            Some(settings.scholarly.crossref_mailto.clone()),
        )));
        let max_bytes = u64::try_from(settings.ingest.max_file_mb)?
            .checked_mul(1_000_000)
            .ok_or("File size limit is too large")?;
        let importer = Importer::new(
            sources.clone(),
            Arc::new(PdfDownloader::new(max_bytes)?),
            db.clone(),
            FileStore::new(db.clone(), data_dir.join("files")).with_max_file_bytes(max_bytes),
            data_dir.join("tmp"),
        );
        let kaggle_vision =
            if settings.models.is_nvidia() && secrets.chat.contains_key("KAGGLE_VISION_URL") {
                let mut client = llm::nvidia::Nvidia::new(None)?;
                client.configure_chat(&secrets.chat);
                client.vision_model(&secrets.chat).map(|alias| {
                    (
                        notebook::visual::VisionClient::Kaggle(Arc::new(client)),
                        alias.to_owned(),
                    )
                })
            } else {
                None
            };
        let state = AppState {
            kaggle_vision,
            model_checks: Arc::default(),
            ocr_disabled: Arc::new(std::sync::atomic::AtomicBool::new(
                settings.ingest.ocr_disabled,
            )),
            pricing,
            description_lock: Arc::default(),
            runtime_settings: Arc::default(),
            events: broadcast::channel(256).0,
            jobs_wake: Arc::default(),
            importer: Arc::new(importer),
            db,
            model,
            embedder,
            settings: Arc::new(settings),
            data_dir,
            model_key_configured,
            cohere_key_configured: secrets.cohere_api_key().is_some(),
            openalex_key_configured: secrets.openalex_api_key().is_some(),
            leptos_options,
        };
        let runner = state.runner(state.pipeline(sources)?);
        drop(secrets);
        let listener = TcpListener::bind(address).await?;
        runner.recover().await?;
        if state.model_key_configured && !state.settings.models.is_nvidia() {
            runner.backfill_embeddings().await?;
        } else if (state.model_key_configured
            || state.settings.models.is_local()
            || state.settings.models.uses_bge())
            && let Some(name) = state.settings.models.local_vector_model()
        {
            let queued = runner.backfill_vectors(Some(name)).await?;
            tracing::info!(queued, "Queued named vector backfill");
        }
        if state.model_key_configured || state.settings.models.is_local() {
            tokio::spawn(check_models(state.model.clone(), state.settings.clone()));
        }

        let app = build_router(state);
        let (stop, stopped) = oneshot::channel();
        let worker = runner.spawn(async move {
            let _ = stopped.await;
        });
        tracing::info!("Listening on http://{address}");
        let served = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                if let Err(error) = tokio::signal::ctrl_c().await {
                    tracing::error!(%error, "Could not listen for Ctrl-C");
                }
                let _ = stop.send(());
            })
            .await;
        worker.await?;
        served?;
        Ok(())
    }

    async fn check_models(model: Arc<dyn LanguageModel>, settings: Arc<Settings>) {
        let Ok(available) = model.list_models().await else {
            tracing::warn!("Could not check model availability");
            return;
        };
        let models = &settings.models;
        for (role, name) in [
            ("answer", models.answer()),
            ("utility", models.utility()),
            (
                "embedding",
                models
                    .local_vector_model()
                    .unwrap_or(&models.embedding_model),
            ),
        ] {
            if role == "embedding" && (models.is_local() || models.uses_bge()) {
                continue;
            }
            if !available.iter().any(|model| model.id == name) {
                tracing::warn!(role, model = %name, "Configured model unavailable");
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn portable_site_requires_all_browser_assets_next_to_executable() -> std::io::Result<()> {
            let root = tempfile::tempdir()?;
            let exe = root.path().join("paper-graph.exe");
            let site = root.path().join("site");
            assert_eq!(portable_site(&exe)?, None);
            std::fs::create_dir_all(site.join("pkg"))?;
            for ext in ["css", "js", "wasm"] {
                assert!(portable_site(&exe).is_err());
                std::fs::write(site.join(format!("pkg/paper-graph.{ext}")), "data")?;
            }
            assert_eq!(portable_site(&exe)?, Some(site));
            Ok(())
        }

        fn command(args: &[&str]) -> Option<Command> {
            parse(&args.iter().map(OsString::from).collect::<Vec<_>>())
        }

        #[test]
        fn serve_is_optional() {
            for prefix in [vec![], vec!["serve"]] {
                assert_eq!(command(&prefix), Some(Command::Serve(None)));
                let mut args = prefix;
                args.extend(["--data-dir", "my papers"]);
                assert_eq!(
                    command(&args),
                    Some(Command::Serve(Some("my papers".into())))
                );
            }
        }

        #[test]
        fn standalone_commands() {
            assert_eq!(command(&["--help"]), Some(Command::Help));
            assert_eq!(command(&["--version"]), Some(Command::Version));
            assert_eq!(
                command(&["extract", "paper.pdf"]),
                Some(Command::Extract("paper.pdf".into(), Limits::default()))
            );
            assert_eq!(
                command(&["extract-ocr", "local models", "paper.pdf"]),
                Some(Command::ExtractOcr(
                    "paper.pdf".into(),
                    Limits::default(),
                    "local models".into()
                ))
            );
            assert_eq!(command(&["extract-ocr", "local models"]), None);
            assert!(!USAGE.contains("extract"));
        }

        #[test]
        fn extraction_requires_complete_positive_limits() {
            let mut args = [
                "extract",
                "a",
                "--max-file-bytes",
                "23",
                "--max-pages",
                "4",
                "--max-text-bytes",
                "7",
            ];
            assert_eq!(
                command(&args),
                Some(Command::Extract(
                    "a".into(),
                    Limits {
                        max_file_bytes: 23,
                        max_pages: 4,
                        max_text_bytes: 7,
                    }
                ))
            );
            for invalid in ["0", "-1", "+4", "", "abc", "18446744073709551616"] {
                args[5] = invalid;
                assert_eq!(command(&args), None);
            }
            args[5] = "1";
            args[4] = "--unknown";
            assert_eq!(command(&args), None);
        }

        #[test]
        fn rejects_unknown_missing_and_extra_arguments() {
            for args in [
                &["--unknown"][..],
                &["serve", "--host", "0.0.0.0"],
                &["--data-dir"],
                &["--data-dir", "--help"],
                &["--data-dir", ""],
                &["serve", "--data-dir", "one", "--data-dir", "two"],
                &["extract"],
                &["extract", "a", "b"],
                &["--help", "extra"],
            ] {
                assert_eq!(command(args), None, "{args:?}");
            }
        }
    }
}
