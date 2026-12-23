//! Shared application state, HTTP routes and persistent model accounting.

use std::{path::PathBuf, sync::Arc};

use axum::{Router, extract::FromRef, middleware::from_fn_with_state};
use domain::{dto::PaperStatusEvent, settings::Settings};
use extract::{pdf::Limits, subprocess::ChildCommand};
use futures::future::BoxFuture;
use ingest::{
    embed::EmbedConfig,
    import::Importer,
    metadata::MetadataResolver,
    pipeline::{ExtractConfig, Pipeline},
    runner::Runner,
};
use leptos::config::LeptosOptions;
use leptos_axum::{LeptosRoutes, file_and_error_handler, generate_route_list};
use llm::{
    metered::{UsageEntry, UsageSink},
    traits::{Embedder, LanguageModel, ModelError},
};
use scholar::{CacheBackend, ScholarError, ScholarlySource, SourceKind};
use store::{
    authors::AuthorRepo,
    db::{Db, StoreError},
    files::FileStore,
    jobs::JobRepo,
    papers::PaperRepo,
    passages::PassageRepo,
    scholar_cache::ScholarCacheRepo,
    usage::{NewUsageRecord, UsageRepo, month_bounds},
};
use time::OffsetDateTime;
use tokio::sync::{Notify, broadcast};

use crate::{
    app::{App, shell},
    guard::{GuardConfig, localhost_guard},
};

/// Dependencies shared by server-rendered pages and server functions.
#[derive(Clone)]
pub struct AppState {
    pub kaggle_vision: Option<(notebook::visual::VisionClient, String)>,
    pub ocr_disabled: Arc<std::sync::atomic::AtomicBool>,
    pub model_checks: Arc<crate::api::health::probes::Cache>,
    /// Shared with the metered embedding and generation clients.
    pub pricing: llm::metered::Pricing,
    /// Serialize paid generation for an uncached graph explanation.
    pub description_lock: Arc<tokio::sync::Mutex<()>>,
    /// Runtime edits are shared across all requests.
    pub runtime_settings: Arc<tokio::sync::RwLock<Option<Arc<Settings>>>>,
    /// Ingestion status changes for connected clients.
    pub events: broadcast::Sender<PaperStatusEvent>,
    /// Signals newly queued ingestion work.
    pub jobs_wake: Arc<Notify>,
    /// Identifier lookup and PDF import service.
    pub importer: Arc<Importer>,
    /// Local notebook database.
    pub db: Db,
    /// Text and structured generation provider.
    pub model: Arc<dyn LanguageModel>,
    /// Embedding provider.
    pub embedder: Arc<dyn Embedder>,
    /// Validated server settings.
    pub settings: Arc<Settings>,
    /// Root for local notebook data.
    pub data_dir: PathBuf,
    /// Whether a credential for the active provider was supplied at startup.
    pub model_key_configured: bool,
    pub cohere_key_configured: bool,
    /// Whether an OpenAlex credential was supplied at startup.
    pub openalex_key_configured: bool,
    /// Rendering and static asset configuration.
    pub leptos_options: LeptosOptions,
}

impl AppState {
    /// Maximum number of similar neighbors chosen for each paper.
    pub async fn graph_limit(&self) -> Result<usize, domain::error::AppError> {
        Ok(usize::try_from(self.current_settings().await?.graph.similar_top_k).unwrap_or(5))
    }
    /// Use the settings in effect when the request starts.
    pub async fn ask_service(&self) -> Result<notebook::ask::AskService, domain::error::AppError> {
        let settings = self.current_settings().await?;
        let vision = if let Some(port) = settings.models.vision_port() {
            Some((
                notebook::visual::VisionClient::Local(llm::local::LocalLlama::new(port)?),
                settings.models.local_vision_model.clone(),
            ))
        } else if settings.models.is_nvidia() {
            self.kaggle_vision.clone()
        } else {
            None
        };
        let image_verifier = if let Some((client, model)) = vision {
            let worker =
                std::env::current_exe().map_err(|_| domain::error::AppError::ModelUnavailable {
                    reason: "The local PDF worker is unavailable.".into(),
                })?;
            Some(Arc::new(notebook::visual::PdfImageVerifier {
                files: FileStore::new(self.db.clone(), self.data_dir.join("files")),
                worker,
                limits: Limits::from_settings(&settings.ingest),
                client,
                model,
            }) as Arc<dyn notebook::visual::ImageVerifier>)
        } else if settings.models.is_nvidia()
            && settings.models.answer() == domain::settings::NVIDIA_SUPER
            && std::env::var("PAPER_GRAPH_NVIDIA_VISION").as_deref() == Ok("1")
        {
            let worker =
                std::env::current_exe().map_err(|_| domain::error::AppError::ModelUnavailable {
                    reason: "The PDF worker is unavailable.".into(),
                })?;
            Some(Arc::new(notebook::visual::NvidiaPageVerifier {
                files: FileStore::new(self.db.clone(), self.data_dir.join("files")),
                worker,
                limits: Limits::from_settings(&settings.ingest),
                model: self.model.clone(),
            }) as Arc<dyn notebook::visual::ImageVerifier>)
        } else {
            None
        };
        Ok(notebook::ask::AskService {
            db: self.db.clone(),
            settings,
            model: self.model.clone(),
            embedder: self.embedder.clone(),
            key_configured: self.model_key_configured,
            image_verifier,
        })
    }
    /// Settings in force for the next model request.
    pub async fn current_settings(&self) -> Result<Arc<Settings>, domain::error::AppError> {
        Ok(self
            .runtime_settings
            .read()
            .await
            .clone()
            .unwrap_or_else(|| self.settings.clone()))
    }
    /// Build the configured pipeline with the same providers used by imports.
    pub fn pipeline(&self, sources: Vec<Arc<dyn ScholarlySource>>) -> std::io::Result<Pipeline> {
        let settings = &self.settings.ingest;
        let limits = Limits::from_settings(settings);
        let command = ChildCommand::current()?;
        if !settings.ocr_disabled && settings.ocr_model_dir.is_some() && !extract::pdf::OCR_ENABLED
        {
            return Err(std::io::Error::other(
                "OCR is configured. Build with the paper-graph ocr feature to use it.",
            ));
        }
        let resolver = MetadataResolver::new(
            sources,
            self.model.clone(),
            self.settings.models.utility().to_owned(),
        );
        Ok(Pipeline::new(
            PaperRepo::new(self.db.clone()).with_max_pages(settings.max_pages),
            FileStore::new(self.db.clone(), self.data_dir.join("files"))
                .with_max_file_bytes(limits.max_file_bytes),
            PassageRepo::new(self.db.clone()),
            ExtractConfig {
                command,
                ocr_model_dir: settings.ocr_model_dir.as_deref().map(PathBuf::from),
                limits,
                timeout: std::time::Duration::from_secs(
                    settings.extract_timeout_secs.unsigned_abs(),
                ),
            },
            Arc::new(resolver),
            AuthorRepo::new(self.db.clone()),
            self.data_dir.join("extracted"),
            Default::default(),
            Arc::new(crate::api::health::probes::IndexEmbedder {
                inner: self.embedder.clone(),
                checks: self.model_checks.clone(),
                manual: false,
            }),
            EmbedConfig {
                model: self
                    .settings
                    .models
                    .local_vector_model()
                    .unwrap_or(&self.settings.models.embedding_model)
                    .to_owned(),
            },
        )
        .with_ocr_disabled(self.ocr_disabled.clone())
        .with_local_vectors(self.settings.models.local_vector_model().is_some())
        .with_graph_limit(usize::try_from(self.settings.graph.similar_top_k).unwrap_or(5)))
    }

    /// Attach a pipeline to this application's queue and status channels.
    pub fn runner(&self, pipeline: Pipeline) -> Runner {
        Runner::new(
            JobRepo::new(self.db.clone()),
            PaperRepo::new(self.db.clone()),
            Arc::new(pipeline),
            usize::try_from(self.settings.ingest.concurrent_jobs).unwrap_or(1),
            self.events.clone(),
            self.jobs_wake.clone(),
        )
    }
}

/// Persistent cache for UTF-8 scholarly responses.
pub struct StoreScholarCache(pub ScholarCacheRepo);

fn cache_error(_: StoreError) -> ScholarError {
    ScholarError::Unavailable {
        reason: "scholarly cache unavailable".into(),
    }
}

impl CacheBackend for StoreScholarCache {
    fn get(
        &self,
        source: SourceKind,
        key: &str,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, ScholarError>> {
        let key = key.to_owned();
        Box::pin(async move {
            Ok(self
                .0
                .get(source.as_str(), &key)
                .await
                .map_err(cache_error)?
                .map(String::into_bytes))
        })
    }

    fn put(
        &self,
        source: SourceKind,
        key: &str,
        body: Vec<u8>,
    ) -> BoxFuture<'_, Result<(), ScholarError>> {
        let key = key.to_owned();
        Box::pin(async move {
            if let Ok(body) = String::from_utf8(body) {
                self.0
                    .put(source.as_str(), &key, body)
                    .await
                    .map_err(cache_error)?;
            }
            Ok(())
        })
    }
}

impl FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos_options.clone()
    }
}

/// Builds the guarded application without opening a listening socket.
pub fn build_router(state: AppState) -> Router {
    let Ok(port) = u16::try_from(state.settings.server.port) else {
        // Invalid manually constructed state must never serve the application.
        return Router::new();
    };
    let options = LeptosOptions::from_ref(&state);

    // Leptos 0.8 registers server functions and calls provide_context(state.clone())
    // for both their handlers and page renders.
    Router::new()
        .leptos_routes(&state, generate_route_list(App), move || {
            shell(options.clone())
        })
        // On a static file miss Leptos provides AppState and sets the rendered page's status to 404.
        .merge(crate::routes::router())
        .fallback(file_and_error_handler::<AppState, _>(shell))
        .with_state(state)
        .layer(from_fn_with_state(GuardConfig { port }, localhost_guard))
}

/// Records model costs against the local database's UTC calendar months.
pub struct StoreUsageSink(UsageRepo);

impl StoreUsageSink {
    /// Uses the same usage repository as the notebook's spending reports.
    #[must_use]
    pub fn new(repo: UsageRepo) -> Self {
        Self(repo)
    }
}

fn usage_error(error: StoreError) -> ModelError {
    tracing::error!(%error, "Usage store operation failed");
    ModelError::Unavailable {
        reason: "usage store unavailable".into(),
    }
}

impl UsageSink for StoreUsageSink {
    fn record(&self, entry: UsageEntry) -> BoxFuture<'_, Result<(), ModelError>> {
        Box::pin(async move {
            self.0
                .insert(NewUsageRecord {
                    at: OffsetDateTime::now_utc(),
                    operation: entry.operation,
                    topic_id: entry.topic_id,
                    model: entry.model,
                    input_tokens: u64::from(entry.input_tokens),
                    output_tokens: u64::from(entry.output_tokens),
                    estimated_cost_usd: entry.estimated_cost_usd,
                })
                .await
                .map_err(usage_error)?;
            Ok(())
        })
    }

    fn month_spend_usd(&self) -> BoxFuture<'_, Result<f64, ModelError>> {
        Box::pin(async move {
            let (start, end) = month_bounds(OffsetDateTime::now_utc());
            self.0
                .month_total_usd(start, end)
                .await
                .map_err(usage_error)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use domain::{
        enums::UsageOperation,
        values::{TopicDescription, TopicName},
    };
    use llm::stub::{HashEmbedder, StubLanguageModel};
    use store::topics::TopicRepo;
    use tower::ServiceExt;

    #[tokio::test]
    async fn scholarly_cache_scopes_text_and_skips_binary() -> Result<(), Box<dyn std::error::Error>>
    {
        let cache = StoreScholarCache(ScholarCacheRepo::new(Db::open_in_memory()?));
        let key = "10.18653/v1/n19-1423";
        let body = "paper r\u{e9}sum\u{e9}".as_bytes().to_vec();
        cache.put(SourceKind::Crossref, key, body.clone()).await?;
        cache.put(SourceKind::OpenAlex, key, vec![0xff]).await?;
        assert_eq!(cache.get(SourceKind::Crossref, key).await?, Some(body));
        assert_eq!(cache.get(SourceKind::OpenAlex, key).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn spending_only_counts_current_month() -> Result<(), Box<dyn std::error::Error>> {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let sink = StoreUsageSink::new(repo.clone());
        repo.insert(NewUsageRecord {
            at: OffsetDateTime::UNIX_EPOCH,
            operation: UsageOperation::Answer,
            topic_id: None,
            model: "stub".into(),
            input_tokens: 1,
            output_tokens: 1,
            estimated_cost_usd: 10.0,
        })
        .await?;
        let entry = UsageEntry {
            operation: UsageOperation::Answer,
            topic_id: None,
            model: "stub".into(),
            input_tokens: u32::MAX,
            output_tokens: 1,
            estimated_cost_usd: 0.25,
        };
        sink.record(entry.clone()).await?;
        assert_eq!(sink.month_spend_usd().await?, 0.25);
        let invalid = UsageEntry {
            estimated_cost_usd: -1.0,
            ..entry
        };
        assert!(
            matches!(sink.record(invalid).await, Err(ModelError::Unavailable { reason }) if reason == "usage store unavailable")
        );
        Ok(())
    }

    #[tokio::test]
    async fn serves_and_guards_pages_assets_and_fallback() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempfile::tempdir()?;
        let mut settings = Settings::default();
        settings.server.port = 8123;
        let host = "127.0.0.1:8123";
        let site = dir.path().join("site");
        tokio::fs::create_dir_all(site.join("pkg")).await?;
        tokio::fs::write(site.join("pkg/test.css"), "body {}").await?;
        let db = Db::open_in_memory()?;
        let topics = TopicRepo::new(db.clone());
        let app = build_router(AppState {
            kaggle_vision: None,
            model_checks: Arc::default(),
            ocr_disabled: Arc::default(),
            pricing: llm::metered::Pricing::from(&settings),
            description_lock: Arc::default(),
            runtime_settings: Arc::default(),
            events: broadcast::channel(256).0,
            jobs_wake: Arc::default(),
            importer: Arc::new(Importer::new(
                vec![],
                Arc::new(scholar::download::PdfDownloader::new(1)?),
                db.clone(),
                FileStore::new(db.clone(), dir.path().join("files")),
                dir.path().join("tmp"),
            )),
            db,
            model: Arc::new(StubLanguageModel::new()),
            embedder: Arc::new(HashEmbedder),
            settings: Arc::new(settings),
            data_dir: dir.path().to_owned(),
            model_key_configured: false,
            cohere_key_configured: false,
            openalex_key_configured: false,
            leptos_options: LeptosOptions::builder()
                .output_name("paper-graph")
                .site_root(site.to_string_lossy().into_owned())
                .build(),
        });
        let get =
            |path: &str, host: &str| Request::get(path).header("Host", host).body(Body::empty());
        let page = app.clone().oneshot(get("/", host)?).await?;
        assert_eq!(page.status(), StatusCode::OK);
        let html = to_bytes(page.into_body(), 1024 * 1024).await?;
        let html = std::str::from_utf8(&html)?;
        assert!(html.contains("<h1>Topics</h1>"));
        assert!(html.contains("aria-label=\"Main navigation\""));
        assert!(!html.contains("class=\"status-banner\""));
        assert!(html.contains("Create a topic to organize your papers."));

        let id = topics
            .create(
                TopicName::new("Transformers")?,
                Some(TopicDescription::new("Attention & memory")?),
            )
            .await?;
        let page = app.clone().oneshot(get("/", host)?).await?;
        assert_eq!(page.status(), StatusCode::OK);
        let html = to_bytes(page.into_body(), 1024 * 1024).await?;
        let html = std::str::from_utf8(&html)?;
        assert!(html.contains(&format!("href=\"/topics/{id}\"")));
        assert!(html.contains("Attention &amp; memory"));
        assert!(html.contains("0 papers"));

        let asset = app.clone().oneshot(get("/pkg/test.css", host)?).await?;
        assert_eq!(asset.status(), StatusCode::OK);
        assert_eq!(to_bytes(asset.into_body(), 1024).await?, "body {}");

        let missing = app.clone().oneshot(get("/nope", host)?).await?;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let html = to_bytes(missing.into_body(), 1024 * 1024).await?;
        assert!(std::str::from_utf8(&html)?.contains("Page not found"));

        for path in ["/", "/pkg/test.css", "/nope"] {
            let response = app.clone().oneshot(get(path, "evil.com")?).await?;
            assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST);
        }
        let post = Request::post("/api/create_topic")
            .header("Host", host)
            .header("Origin", "https://evil.com")
            .body(Body::empty())?;
        assert_eq!(app.oneshot(post).await?.status(), StatusCode::FORBIDDEN);
        Ok(())
    }
}
