//! In-process SSR fixtures shared by the web integration tests.
//!
//! Include this module from a test crate gated with `#![cfg(feature = "ssr")]`.

// Each integration test crate uses a different subset of these helpers.
#![allow(dead_code)]

pub fn review(claims: &[(&str, &str)]) -> serde_json::Value {
    let checks: Vec<_> = claims
        .iter()
        .map(|(claim, quote)| {
            serde_json::json!({
                "marker":"S1","claim":claim,"quote":quote,"supported":true
            })
        })
        .collect();
    serde_json::json!({"supported":true,"claims":checks})
}

use std::{
    error::Error,
    fs,
    io::{self, Write},
    net::{Ipv4Addr, SocketAddr},
    num::NonZeroU16,
    path::PathBuf,
    str::Utf8Error,
    sync::Arc,
    time::Duration,
};

use axum::{
    Form, Router,
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header},
    response::IntoResponse,
};
use domain::settings::Settings;
use extract::pdf::{ExtractError, ExtractedDocument, extract_pdf};
use futures::{future::BoxFuture, stream::BoxStream};
use http_body_util::BodyExt;
use ingest::{
    import::Importer,
    pipeline::{ExtractConfig, Extractor},
};
use leptos::config::LeptosOptions;
use llm::{
    metered::{Metered, Pricing},
    stub::{HashEmbedder, StubLanguageModel},
    traits::{
        GenerationRequest, JsonResponse, JsonSchema, LanguageModel, ModelError, ModelInfo,
        TextEvent,
    },
};
use paper_graph_web::server::{AppState, StoreUsageSink, build_router};
use scholar::{
    MemoryCache, ScholarlySource,
    crossref::CrossrefClient,
    download::{DownloadError, PdfDownloader, PdfResponse, PdfTransport},
    fixture::{FixtureFetch, FixtureScholarlySource},
};
use serde::{Serialize, de::DeserializeOwned};
use store::files::FileStore;
use store::{db::Db, usage::UsageRepo};
use tempfile::TempDir;
use tokio::sync::{broadcast, oneshot};
use tower::ServiceExt;

/// Combines setup and request errors so tests can propagate them with `?`.
pub type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

/// Returns the workspace's `fixtures/` directory (`fixtures/pdf/`, `fixtures/scholar/`) without creating it.
pub fn fixtures_dir() -> PathBuf {
    // The manifest lives under crates/web.
    let mut workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    workspace.pop();
    workspace.pop();
    workspace.join("fixtures")
}

/// A production router with offline providers and isolated data.
pub struct TestApp {
    /// The guarded router, also available for raw requests in guard tests.
    pub router: Router,
    /// The application state shared with the router.
    pub state: AppState,
    /// The scripted model, available for inspecting recorded calls.
    pub stub_model: Arc<StubLanguageModel>,
    host: HeaderValue,
    origin: HeaderValue,
    sources: Vec<Arc<dyn ScholarlySource>>,
    stop: Option<oneshot::Sender<()>>,
    // Drop the router and state before removing their SQLite files on Windows.
    _data_dir: Arc<TempDir>,
}

impl TestApp {
    /// Starts with default settings, an empty model script and no usage metering.
    #[must_use]
    pub fn builder() -> TestAppBuilder {
        TestAppBuilder {
            settings: Settings::default(),
            stub_model: StubLanguageModel::new(),
            site_root: None,
            openai_key_configured: true,
            metered: false,
        }
    }

    /// Start ingestion on the current runtime. Dropping the app signals shutdown.
    pub async fn with_runner(mut self) -> TestResult<Self> {
        let pipeline = self
            .state
            .pipeline(self.sources.clone())?
            .with_extractor(FixtureExtractor);
        let runner = self.state.runner(pipeline);
        runner.recover().await?;
        let (stop, stopped) = oneshot::channel();
        self.stop = Some(stop);
        runner.spawn(async move {
            let _ = stopped.await;
        });
        Ok(self)
    }

    /// Sends a GET with the local Host header.
    ///
    /// # Errors
    /// Returns an error for an invalid path, failed body read or stalled response.
    pub async fn get(&self, path: &str) -> TestResult<TestResponse> {
        let request = Request::get(path).body(Body::empty())?;
        let route = request.uri().path().to_owned();
        tokio::time::timeout(Duration::from_secs(10), self.send(request))
            .await
            .map_err(|_| {
                io::Error::new(io::ErrorKind::TimedOut, format!("GET {route} timed out"))
            })?
    }

    /// Sends JSON with the local Host and Origin headers.
    ///
    /// # Errors
    /// Returns an error if the payload cannot be serialized, the path is invalid, or the
    /// response body cannot be read.
    pub async fn post_json(&self, path: &str, value: &impl Serialize) -> TestResult<TestResponse> {
        let request = Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(value)?))?;
        self.send(request).await
    }

    /// Sends URL-encoded fields with the local Host and Origin headers.
    ///
    /// # Errors
    /// Returns an error if the fields cannot be encoded, the path is invalid, or the
    /// response body cannot be read.
    pub async fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> TestResult<TestResponse> {
        let (encoded, body) = Form(fields).into_response().into_parts();
        if !encoded.status.is_success() {
            return Err(io::Error::other("could not encode test form fields").into());
        }
        let mut request = Request::post(path).body(body)?;
        *request.headers_mut() = encoded.headers;
        self.send(request).await
    }

    /// Sends a request through the router, setting the local Host and the same-site Origin for POSTs.
    /// Guard rejection tests can send directly through [`Self::router`].
    ///
    /// # Errors
    /// Returns an error if the response body cannot be read.
    pub async fn send(&self, request: Request<impl Into<Body>>) -> TestResult<TestResponse> {
        let mut request = request.map(Into::into);
        request
            .headers_mut()
            .insert(header::HOST, self.host.clone());
        if request.method() == Method::POST {
            request
                .headers_mut()
                .insert(header::ORIGIN, self.origin.clone());
        }

        let Ok(response) = self.router.clone().oneshot(request).await;
        let (parts, body) = response.into_parts();
        Ok(TestResponse {
            status: parts.status,
            headers: parts.headers,
            body: body.collect().await?.to_bytes(),
        })
    }
}

/// Configures the dependencies and settings for a [`TestApp`].
pub struct TestAppBuilder {
    settings: Settings,
    stub_model: StubLanguageModel,
    site_root: Option<PathBuf>,
    openai_key_configured: bool,
    metered: bool,
}

impl TestAppBuilder {
    /// Applies overrides to the test's settings.
    #[must_use]
    pub fn settings(mut self, configure: impl FnOnce(&mut Settings)) -> Self {
        configure(&mut self.settings);
        self
    }

    /// Supplies a model script for generation requests.
    #[must_use]
    pub fn stub_model(mut self, stub_model: StubLanguageModel) -> Self {
        self.stub_model = stub_model;
        self
    }

    /// Serves static assets from this path instead of a new empty directory.
    #[must_use]
    pub fn site_root(mut self, site_root: impl Into<PathBuf>) -> Self {
        self.site_root = Some(site_root.into());
        self
    }

    /// Sets the credential availability flag seen by the UI, which defaults to true.
    #[must_use]
    pub fn openai_key_configured(mut self, configured: bool) -> Self {
        self.openai_key_configured = configured;
        self
    }

    /// Enables production budget checks and usage recording for scripted model calls.
    #[must_use]
    pub fn metered(mut self, enabled: bool) -> Self {
        self.metered = enabled;
        self
    }

    /// Opens a migrated database and builds the guarded SSR router.
    ///
    /// # Errors
    /// Returns an error for an invalid port, an invalid site path, or database or directory
    /// setup failures.
    pub fn build(self) -> TestResult<TestApp> {
        self.build_in(Arc::new(tempfile::tempdir()?))
    }

    /// Builds a fresh router and database connection in a directory shared across restarts.
    ///
    /// # Errors
    /// Returns an error for an invalid port, an invalid site path, or database or directory
    /// setup failures.
    pub fn build_in(self, data_dir: Arc<TempDir>) -> TestResult<TestApp> {
        let port = NonZeroU16::try_from(u16::try_from(self.settings.server.port)?)?;
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port.get()));
        let host = HeaderValue::from_str(&address.to_string())?;
        let origin = HeaderValue::from_str(&format!("http://{address}"))?;

        let site_root = match self.site_root {
            Some(path) => path,
            None => {
                let path = data_dir.path().join("site");
                fs::create_dir_all(&path)?;
                path
            }
        };
        let site_root = site_root.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "site root must be UTF-8")
        })?;
        let leptos_options = LeptosOptions::builder()
            .output_name("paper-graph")
            .site_root(site_root)
            .site_addr(address)
            .build();

        let db = Db::open(&data_dir.path().join("paper-graph.db"))?;
        let stub_model = Arc::new(self.stub_model);
        let pricing = Pricing::from(&self.settings);
        let model: Arc<dyn LanguageModel> = if self.metered {
            let sink = StoreUsageSink::new(UsageRepo::new(db.clone()));
            Arc::new(Metered::new(
                SharedStub(Arc::clone(&stub_model)),
                Arc::new(sink),
                pricing.clone(),
            ))
        } else {
            stub_model.clone()
        };

        fs::create_dir_all(data_dir.path().join("tmp"))?;
        let sources: Vec<Arc<dyn ScholarlySource>> = vec![
            Arc::new(FixtureScholarlySource),
            Arc::new(CrossrefClient::new(
                Arc::new(FixtureFetch),
                Arc::new(MemoryCache::default()),
                None,
            )),
        ];
        let max_bytes = u64::try_from(self.settings.ingest.max_file_mb)?.saturating_mul(1_000_000);
        let importer = Importer::new(
            sources.clone(),
            Arc::new(PdfDownloader::with_transport(FixturePdf, max_bytes)),
            db.clone(),
            FileStore::new(db.clone(), data_dir.path().join("files"))
                .with_max_file_bytes(max_bytes),
            data_dir.path().join("tmp"),
        );
        let state = AppState {
            kaggle_vision: None,
            model_checks: Arc::default(),
            ocr_disabled: Arc::default(),
            pricing,
            description_lock: Arc::default(),
            runtime_settings: Arc::default(),
            importer: Arc::new(importer),
            events: broadcast::channel(256).0,
            jobs_wake: Arc::default(),
            db,
            model,
            embedder: Arc::new(HashEmbedder),
            settings: Arc::new(self.settings),
            data_dir: data_dir.path().to_owned(),
            model_key_configured: self.openai_key_configured,
            cohere_key_configured: false,
            openalex_key_configured: false,
            leptos_options,
        };
        Ok(TestApp {
            sources,
            stop: None,
            router: build_router(state.clone()),
            state,
            stub_model,
            host,
            origin,
            _data_dir: data_dir,
        })
    }
}

/// Builds a multipart request with PDF parts and an optional ID field, streamed in chunks.
///
/// # Errors
/// Returns an error if the body cannot be encoded or the request path is invalid.
pub fn multipart(
    path: &str,
    id: Option<(&str, i64)>,
    files: &[(&str, &[u8])],
) -> TestResult<Request<Body>> {
    let mut body = Vec::new();
    for (name, bytes) in files {
        write!(
            body,
            "--BOUNDARY\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: application/pdf\r\n\r\n"
        )?;
        body.extend_from_slice(bytes);
        body.extend_from_slice(b"\r\n");
    }
    if let Some((field, value)) = id {
        write!(
            body,
            "--BOUNDARY\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
        )?;
    }
    body.extend_from_slice(b"--BOUNDARY--\r\n");
    // Yield between frames so the parser cannot buffer the entire batch in one poll.
    let total = body.len();
    let frames = futures::stream::unfold(Bytes::from(body), move |mut bytes| async move {
        if bytes.is_empty() {
            return None;
        }
        if bytes.len() < total {
            tokio::task::yield_now().await;
        }
        let frame = bytes.split_to(bytes.len().min(16_384));
        Some((Ok::<_, io::Error>(frame), bytes))
    });
    Ok(Request::post(path)
        .header(
            header::CONTENT_TYPE,
            "multipart/form-data; boundary=BOUNDARY",
        )
        .body(Body::from_stream(frames))?)
}

// Metered requires LanguageModel on its inner type. Forward through the Arc
// so the metered model and the test's typed handle share one script and log.
struct SharedStub(Arc<StubLanguageModel>);

impl LanguageModel for SharedStub {
    fn stream_text(
        &self,
        request: GenerationRequest,
    ) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        self.0.stream_text(request)
    }

    fn generate_json(
        &self,
        request: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        self.0.generate_json(request, schema)
    }

    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        self.0.list_models()
    }
}

/// The status, headers and collected body of an in-process response.
pub struct TestResponse {
    /// The HTTP status.
    pub status: StatusCode,
    /// The HTTP headers.
    pub headers: HeaderMap,
    /// The raw body bytes.
    pub body: Bytes,
}

impl TestResponse {
    /// Borrows the body as UTF-8 text.
    ///
    /// # Errors
    /// Returns [`Utf8Error`] when the response is not valid UTF-8.
    pub fn text(&self) -> Result<&str, Utf8Error> {
        std::str::from_utf8(&self.body)
    }

    /// Deserializes the body as JSON.
    ///
    /// # Errors
    /// Returns a [`serde_json::Error`] if the body cannot be deserialized as `T`.
    pub fn json<T: DeserializeOwned>(&self) -> serde_json::Result<T> {
        serde_json::from_slice(&self.body)
    }
}

struct FixtureExtractor;

impl Extractor for FixtureExtractor {
    fn extract<'a>(
        &self,
        config: &'a ExtractConfig,
        path: &'a std::path::Path,
    ) -> BoxFuture<'a, Result<ExtractedDocument, ExtractError>> {
        Box::pin(async move { extract_pdf(path, &config.limits) })
    }
}

struct FixturePdf;

impl PdfTransport for FixturePdf {
    fn get(&self, _: url::Url) -> BoxFuture<'_, Result<PdfResponse, DownloadError>> {
        Box::pin(async {
            let bytes = tokio::fs::read(fixtures_dir().join("pdf/generated/valid-3pages.pdf"))
                .await
                .map_err(|_| DownloadError::Io)?;
            Ok(PdfResponse {
                status: 200,
                location: None,
                content_length: None,
                body: Box::pin(futures::stream::iter([Ok(bytes.into())])),
            })
        })
    }
}
