//! Shared application state, HTTP routes and persistent model accounting.

use std::{path::PathBuf, sync::Arc};

use axum::{Router, extract::FromRef, middleware::from_fn_with_state};
use domain::settings::Settings;
use futures::future::BoxFuture;
use leptos::config::LeptosOptions;
use leptos_axum::{LeptosRoutes, file_and_error_handler, generate_route_list};
use llm::{
    metered::{UsageEntry, UsageSink},
    traits::{Embedder, LanguageModel, ModelError},
};
use store::{
    db::{Db, StoreError},
    usage::{NewUsageRecord, UsageRepo, month_bounds},
};
use time::OffsetDateTime;

use crate::{
    app::{App, shell},
    guard::{GuardConfig, localhost_guard},
};

/// Dependencies shared by server-rendered pages and server functions.
#[derive(Clone)]
pub struct AppState {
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
    /// Whether an OpenAI credential was supplied at startup.
    pub openai_key_configured: bool,
    /// Whether an OpenAlex credential was supplied at startup.
    pub openalex_key_configured: bool,
    /// Rendering and static asset configuration.
    pub leptos_options: LeptosOptions,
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
    use domain::enums::UsageOperation;
    use llm::stub::{HashEmbedder, StubLanguageModel};
    use tower::ServiceExt;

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
        let app = build_router(AppState {
            db: Db::open_in_memory()?,
            model: Arc::new(StubLanguageModel::new()),
            embedder: Arc::new(HashEmbedder),
            settings: Arc::new(settings),
            data_dir: dir.path().to_owned(),
            openai_key_configured: false,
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
        assert!(std::str::from_utf8(&html)?.contains("paper-graph"));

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
