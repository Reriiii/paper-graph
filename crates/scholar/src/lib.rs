//! Resolves scholarly identifiers and retrieves paper metadata.
//!
//! Cache and rate-limit lookups through arXiv, OpenAlex, and Crossref.
//! Leave citation matching to the graph crate.

#![forbid(unsafe_code)]

use std::{collections::HashMap, net::IpAddr, sync::Mutex, time::Duration};

use domain::{
    error::AppError,
    values::{ArxivId, Doi, Identifier},
};
use futures::{Stream, StreamExt, future::BoxFuture};
use reqwest::{
    Url,
    dns::{Addrs, Name, Resolve, Resolving},
    header::{ACCEPT, RETRY_AFTER},
    redirect::Policy,
};
use thiserror::Error;
use time::{OffsetDateTime, format_description::well_known::Rfc2822};

pub mod arxiv;
pub mod crossref;
pub mod download;
pub mod fixture;
pub mod openalex;

/// Metadata returned for a scholarly work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkMetadata {
    /// Title of the work.
    pub title: String,
    /// Authors' names in publication order.
    pub authors: Vec<String>,
    /// Publication year, when known.
    pub year: Option<i32>,
    /// Plain-text abstract, when available.
    pub abstract_text: Option<String>,
    /// Normalized DOI, when known.
    pub doi: Option<Doi>,
    /// Unversioned arXiv ID, when known.
    pub arxiv_id: Option<ArxivId>,
    /// OpenAlex work ID as `W` followed by digits, when known.
    pub openalex_id: Option<String>,
    /// Journal or conference, when known.
    pub venue: Option<String>,
    /// Works cited by this paper that the provider identified.
    pub referenced_works: Vec<ReferencedWork>,
    /// Candidate open-access PDF URL, still subject to download validation.
    pub oa_pdf_url: Option<String>,
    /// Provider that supplied the metadata.
    pub source: SourceKind,
}

/// A work cited by a paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferencedWork {
    /// Normalized DOI, when known.
    pub doi: Option<Doi>,
    /// OpenAlex work ID as `W` followed by digits, when known.
    pub openalex_id: Option<String>,
    /// Title of the cited work, when known.
    pub title: Option<String>,
}

/// Provider of scholarly metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// arXiv preprint API.
    Arxiv,
    /// OpenAlex works API.
    OpenAlex,
    /// Crossref works API.
    Crossref,
}

impl SourceKind {
    /// Returns the lowercase name used for storage.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Arxiv => "arxiv",
            Self::OpenAlex => "openalex",
            Self::Crossref => "crossref",
        }
    }

    fn display_name(self) -> &'static str {
        match self {
            Self::Arxiv => "arXiv",
            Self::OpenAlex => "OpenAlex",
            Self::Crossref => "Crossref",
        }
    }
}

/// Failure to retrieve, cache, or interpret scholarly metadata.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ScholarError {
    /// The provider could not find the work or does not support the identifier kind.
    #[error("scholarly work not found")]
    NotFound,
    /// The provider asked the caller to slow down.
    #[error("scholarly provider rate limit reached")]
    RateLimited {
        /// Suggested wait, when the provider supplies one.
        retry_after: Option<Duration>,
    },
    /// The provider or cache could not be reached or used.
    #[error("scholarly lookup unavailable: {reason}")]
    Unavailable {
        /// Safe diagnostic without response bodies or request credentials.
        reason: String,
    },
    /// The provider returned an unexpected response.
    #[error("invalid scholarly response: {reason}")]
    InvalidResponse {
        /// Safe diagnostic without response bodies or request credentials.
        reason: String,
    },
    /// The response exceeded the body size limit.
    #[error("scholarly response exceeds the size limit")]
    TooLarge,
}

impl ScholarError {
    /// Converts to an application error with a provider name when known.
    #[must_use]
    pub fn into_app_error(self, provider: Option<SourceKind>) -> AppError {
        match self {
            Self::NotFound => AppError::not_found("paper"),
            _ => AppError::ScholarlyUnavailable {
                r#source: provider
                    .map_or("Scholarly metadata", SourceKind::display_name)
                    .to_owned(),
            },
        }
    }
}

impl From<ScholarError> for AppError {
    fn from(error: ScholarError) -> Self {
        error.into_app_error(None)
    }
}

/// Looks up scholarly works by normalized identifier.
pub trait ScholarlySource: Send + Sync {
    /// Looks up metadata, references, and a candidate PDF URL for the identifier.
    ///
    /// # Errors
    ///
    /// Returns [`ScholarError::NotFound`] for unknown works and unsupported
    /// identifier kinds (for example, an arXiv ID passed to Crossref).
    /// Other failures are reported by the corresponding [`ScholarError`] variant.
    fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>>;

    /// Identifies the provider for this source.
    fn kind(&self) -> SourceKind;
}

/// Stores raw response bodies by provider and normalized identifier.
///
/// Backends own expiry and return a cache miss for expired entries.
pub trait CacheBackend: Send + Sync {
    /// Returns the current response body for a key, or `None` on a cache miss.
    ///
    /// # Errors
    ///
    /// Returns [`ScholarError::Unavailable`] when the cache cannot be read.
    fn get(
        &self,
        source: SourceKind,
        key: &str,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, ScholarError>>;

    /// Inserts or replaces a response body for a key.
    ///
    /// # Errors
    ///
    /// Returns [`ScholarError::Unavailable`] when the cache cannot be written.
    fn put(
        &self,
        source: SourceKind,
        key: &str,
        body: Vec<u8>,
    ) -> BoxFuture<'_, Result<(), ScholarError>>;
}

/// Cache implementation that discards writes and always misses.
#[derive(Debug, Default)]
pub struct NoCache;

impl CacheBackend for NoCache {
    fn get(&self, _: SourceKind, _: &str) -> BoxFuture<'_, Result<Option<Vec<u8>>, ScholarError>> {
        Box::pin(async { Ok(None) })
    }

    fn put(&self, _: SourceKind, _: &str, _: Vec<u8>) -> BoxFuture<'_, Result<(), ScholarError>> {
        Box::pin(async { Ok(()) })
    }
}

/// In-memory cache for tests. Entries are kept for the lifetime of the cache.
#[derive(Default)]
pub struct MemoryCache {
    entries: Mutex<HashMap<(SourceKind, String), Vec<u8>>>,
}

impl CacheBackend for MemoryCache {
    fn get(
        &self,
        source: SourceKind,
        key: &str,
    ) -> BoxFuture<'_, Result<Option<Vec<u8>>, ScholarError>> {
        let key = (source, key.to_owned());
        Box::pin(async move {
            let entries = self
                .entries
                .lock()
                .map_err(|_| memory_cache_unavailable())?;
            Ok(entries.get(&key).cloned())
        })
    }

    fn put(
        &self,
        source: SourceKind,
        key: &str,
        body: Vec<u8>,
    ) -> BoxFuture<'_, Result<(), ScholarError>> {
        let key = (source, key.to_owned());
        Box::pin(async move {
            let mut entries = self
                .entries
                .lock()
                .map_err(|_| memory_cache_unavailable())?;
            entries.insert(key, body);
            Ok(())
        })
    }
}

fn memory_cache_unavailable() -> ScholarError {
    ScholarError::Unavailable {
        reason: "in-memory scholarly cache lock is poisoned".to_owned(),
    }
}

/// HTTP transport for scholarly metadata clients.
pub trait Fetch: Send + Sync {
    /// Makes a GET request with the given Accept header and returns any HTTP status.
    ///
    /// # Errors
    ///
    /// Returns [`ScholarError::Unavailable`] if the request or response body
    /// cannot be read and [`ScholarError::TooLarge`] if it exceeds the body limit.
    fn get(&self, url: &str, accept: &str) -> BoxFuture<'_, Result<FetchResponse, ScholarError>>;
}

/// Raw response to a scholarly metadata request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResponse {
    /// HTTP status code, including non-success statuses.
    pub status: u16,
    /// Response body bytes.
    pub body: Vec<u8>,
    /// Delay requested by the Retry-After header, when valid.
    pub retry_after: Option<Duration>,
}

const MAX_RESPONSE_BYTES: usize = 5 * 1024 * 1024;

/// HTTPS transport with a 30-second timeout and 5 MiB streaming body limit.
///
/// Connections use public destinations directly. Redirects are returned to the
/// caller as HTTP responses so credentials stay with the requested endpoint.
#[derive(Debug, Clone)]
pub struct ReqwestFetch {
    client: reqwest::Client,
}

// Share connection policy while letting each transport set its own deadlines.
fn public_https_client() -> reqwest::ClientBuilder {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[expect(deprecated, reason = "R5 selects ring for Windows build compatibility")]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }

    reqwest::Client::builder()
        .user_agent(concat!("paper-graph/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .redirect(Policy::none())
        .dns_resolver(PublicDns)
}

impl ReqwestFetch {
    /// Builds a shared HTTP client with the application's generic User-Agent.
    ///
    /// # Errors
    ///
    /// Returns [`ScholarError::Unavailable`] if the HTTP client cannot be built.
    pub fn new() -> Result<Self, ScholarError> {
        let client = public_https_client()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| ScholarError::Unavailable {
                reason: "could not initialize the scholarly HTTP client".to_owned(),
            })?;
        Ok(Self { client })
    }
}

impl Fetch for ReqwestFetch {
    fn get(&self, url: &str, accept: &str) -> BoxFuture<'_, Result<FetchResponse, ScholarError>> {
        let request = checked_url(url).map(|url| self.client.get(url).header(ACCEPT, accept));
        Box::pin(async move {
            let response = request?
                .send()
                .await
                .map_err(|_| ScholarError::Unavailable {
                    reason: "scholarly HTTP request failed".to_owned(),
                })?;
            let status = response.status().as_u16();
            let retry_after = response
                .headers()
                .get(RETRY_AFTER)
                .and_then(|header| header.to_str().ok())
                .and_then(|value| retry_delay(value, OffsetDateTime::now_utc()));
            if response
                .content_length()
                .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
            {
                return Err(ScholarError::TooLarge);
            }
            let body = read_body(response.bytes_stream()).await?;
            Ok(FetchResponse {
                status,
                body,
                retry_after,
            })
        })
    }
}

fn checked_url(input: &str) -> Result<Url, ScholarError> {
    let invalid_url = || ScholarError::Unavailable {
        reason: "scholarly requests require a public HTTPS URL without user information".to_owned(),
    };
    let url = Url::parse(input).map_err(|_| invalid_url())?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err(invalid_url());
    }
    let host = url.host_str().ok_or_else(invalid_url)?;
    // The connector skips DNS for literal IPs, so check them before sending.
    if let Ok(ip) = host.trim_matches(['[', ']']).parse()
        && !is_public_address(ip)
    {
        return Err(invalid_url());
    }
    Ok(url)
}

struct PublicDns;

impl Resolve for PublicDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addresses = tokio::net::lookup_host((name.as_str().to_owned(), 0)).await?;
            // The connector uses these filtered addresses without resolving the host again.
            let public: Addrs =
                Box::new(addresses.filter(|address| is_public_address(address.ip())));
            Ok(public)
        })
    }
}

fn is_public_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_multicast()
                && !ip.is_documentation()
                && !matches!(
                    ip.octets(),
                    [0 | 240..=255, ..]
                        | [100, 64..=127, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                        | [198, 18..=19, ..]
                )
        }
        // Exclude special assignments, documentation and 6to4 from global unicast.
        IpAddr::V6(ip) => {
            matches!(ip.segments(), [0x2000..=0x3fff, ..])
                && !matches!(
                    ip.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}

fn retry_delay(value: &str, now: OffsetDateTime) -> Option<Duration> {
    if let Ok(seconds) = value.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let until = OffsetDateTime::parse(value, &Rfc2822).ok()?;
    Some((until - now).try_into().unwrap_or(Duration::ZERO))
}

async fn read_body<B: AsRef<[u8]>, E>(
    stream: impl Stream<Item = Result<B, E>>,
) -> Result<Vec<u8>, ScholarError> {
    let mut body = Vec::new();
    let mut stream = std::pin::pin!(stream);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| ScholarError::Unavailable {
            reason: "could not read the scholarly response body".to_owned(),
        })?;
        let chunk = chunk.as_ref();
        if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
            return Err(ScholarError::TooLarge);
        }
        body.extend_from_slice(chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::stream;

    use super::*;
    use crate::fixture::{FixtureFetch, FixtureScholarlySource};

    #[test]
    fn interfaces_are_shareable_trait_objects() {
        fn assert_send_sync<T: Send + Sync>(_: T) {}

        assert_send_sync(Arc::new(FixtureScholarlySource) as Arc<dyn ScholarlySource>);
        assert_send_sync(Arc::new(FixtureFetch) as Arc<dyn Fetch>);
        assert_send_sync(Arc::new(NoCache) as Arc<dyn CacheBackend>);
    }

    #[tokio::test]
    async fn memory_cache_stores_and_replaces_provider_specific_entries() -> Result<(), ScholarError>
    {
        let cache = MemoryCache::default();
        let key = "10.18653/v1/n19-1423";
        assert_eq!(cache.get(SourceKind::Crossref, key).await?, None);
        cache
            .put(SourceKind::Crossref, key, b"first".to_vec())
            .await?;
        cache
            .put(SourceKind::OpenAlex, key, b"other provider".to_vec())
            .await?;
        assert_eq!(
            cache.get(SourceKind::Crossref, key).await?,
            Some(b"first".to_vec())
        );
        cache
            .put(SourceKind::Crossref, key, b"updated".to_vec())
            .await?;
        assert_eq!(
            cache.get(SourceKind::Crossref, key).await?,
            Some(b"updated".to_vec())
        );
        assert_eq!(
            cache.get(SourceKind::OpenAlex, key).await?,
            Some(b"other provider".to_vec())
        );
        assert_eq!(cache.get(SourceKind::OpenAlex, "unknown").await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn no_cache_discards_entries() -> Result<(), ScholarError> {
        NoCache
            .put(SourceKind::Arxiv, "1706.03762", vec![1])
            .await?;
        assert_eq!(NoCache.get(SourceKind::Arxiv, "1706.03762").await?, None);
        Ok(())
    }

    #[test]
    fn maps_errors_to_application_errors_without_diagnostics() {
        assert_eq!(
            AppError::from(ScholarError::NotFound),
            AppError::not_found("paper")
        );
        for error in [
            ScholarError::RateLimited {
                retry_after: Some(Duration::from_secs(10)),
            },
            ScholarError::Unavailable {
                reason: "transport failure".to_owned(),
            },
            ScholarError::InvalidResponse {
                reason: "missing title".to_owned(),
            },
            ScholarError::TooLarge,
        ] {
            assert_eq!(
                AppError::from(error.clone()),
                AppError::ScholarlyUnavailable {
                    r#source: "Scholarly metadata".to_owned(),
                }
            );
            assert_eq!(
                error.into_app_error(Some(SourceKind::OpenAlex)),
                AppError::ScholarlyUnavailable {
                    r#source: "OpenAlex".to_owned(),
                }
            );
        }
    }

    #[tokio::test]
    async fn reqwest_rejects_unsafe_urls_without_exposing_credentials() -> Result<(), ScholarError>
    {
        let fetch = ReqwestFetch::new()?;
        for url in [
            "http://api.openalex.org/works?api_key=test-key",
            "https://127.0.0.1/?api_key=test-key",
            "https://192.168.1.1/?api_key=test-key",
            "https://169.254.169.254/?api_key=test-key",
            "https://[::1]/?api_key=test-key",
            "https://[::ffff:127.0.0.1]/?api_key=test-key",
            "https://[fd00::1]/?api_key=test-key",
            "https://[fe80::1]/?api_key=test-key",
        ] {
            assert!(matches!(fetch.get(url, "application/json").await,
                Err(ScholarError::Unavailable { reason }) if !reason.contains("test-key")));
        }
        assert!(checked_url("https://api.openalex.org/works?api_key=test-key").is_ok());
        Ok(())
    }

    #[test]
    fn parses_retry_after_delay_and_date() {
        let now = OffsetDateTime::UNIX_EPOCH;
        assert_eq!(retry_delay("120", now), Some(Duration::from_secs(120)));
        assert_eq!(
            retry_delay("Thu, 01 Jan 1970 00:00:30 GMT", now),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            retry_delay("Wed, 31 Dec 1969 23:59:59 GMT", now),
            Some(Duration::ZERO)
        );
        assert_eq!(retry_delay("invalid", now), None);
    }

    #[tokio::test]
    async fn response_body_limit_applies_across_chunks() -> Result<(), ScholarError> {
        let first = vec![0; MAX_RESPONSE_BYTES - 1];
        let exact = stream::iter([Ok::<_, ()>(first.as_slice()), Ok(&[1])]);
        assert_eq!(read_body(exact).await?.len(), MAX_RESPONSE_BYTES);

        let oversized = stream::iter([Ok::<_, ()>(first.as_slice()), Ok(&[1, 2])]);
        assert_eq!(read_body(oversized).await, Err(ScholarError::TooLarge));
        Ok(())
    }
}
