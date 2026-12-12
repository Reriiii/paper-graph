//! OpenAlex metadata, references, and open-access PDF locations.

use std::{collections::BTreeMap, fmt, sync::Arc, time::Duration};

use domain::values::{ArxivId, Doi, Identifier, PublicationYear};
use futures::future::BoxFuture;
use reqwest::Url;
use serde::Deserialize;
use serde_json::Number;
use time::OffsetDateTime;
use tokio::{
    sync::Mutex,
    time::{Instant, sleep_until},
};

use crate::{
    CacheBackend, Fetch, FetchResponse, MAX_RESPONSE_BYTES, ReferencedWork, ScholarError,
    ScholarlySource, SourceKind, WorkMetadata,
};

const SOURCE: SourceKind = SourceKind::OpenAlex;
const WORKS_ENDPOINT: &str = "https://api.openalex.org/works";
const ARXIV_DOI_PREFIX: &str = "10.48550/arxiv.";
const REQUEST_INTERVAL: Duration = Duration::from_millis(100);
const DEFAULT_BACKOFF: Duration = Duration::from_secs(3);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

const MAX_TEXT_CHARS: usize = 1_000;
const MAX_ABSTRACT_CHARS: usize = 20_000;
const MAX_ABSTRACT_POSITIONS: usize = 20_000;
const MAX_AUTHORS: usize = 500;
const MAX_REFERENCES: usize = 5_000;
const MAX_PDF_URL_BYTES: usize = 4_096;
const MAX_OPENALEX_ID_BYTES: usize = 32;

/// Looks up scholarly works through the OpenAlex works API.
pub struct OpenAlexClient {
    fetch: Arc<dyn Fetch>,
    cache: Arc<dyn CacheBackend>,
    api_key: Option<String>,
    min_interval: Duration,
    next_request: Mutex<Option<Instant>>,
}

impl fmt::Debug for OpenAlexClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenAlexClient")
            .field("min_interval", &self.min_interval)
            .finish_non_exhaustive()
    }
}

impl OpenAlexClient {
    /// Creates a client with the configured `OPENALEX_API_KEY` and shared HTTP and cache backends.
    /// Lookups are unavailable when the key is absent or blank.
    #[must_use]
    pub fn new(
        fetch: Arc<dyn Fetch>,
        cache: Arc<dyn CacheBackend>,
        api_key: Option<String>,
    ) -> Self {
        Self {
            fetch,
            cache,
            api_key: api_key.filter(|key| !key.trim().is_empty()),
            min_interval: REQUEST_INTERVAL,
            next_request: Mutex::new(None),
        }
    }

    async fn lookup_doi(&self, doi: &str) -> Result<WorkMetadata, ScholarError> {
        let api_key = self
            .api_key
            .as_deref()
            .ok_or_else(|| unavailable("OpenAlex API key not configured"))?;
        if let Some(body) = self.cache.get(SOURCE, doi).await? {
            return parse_work(&body);
        }

        let url = request_url(doi, api_key)?;
        let mut response = self.request(&url).await?;
        if response.status == 429 {
            self.defer_requests(response.retry_after).await;
            response = self.request(&url).await?;
        }

        match response.status {
            200..=299 => {
                let work = parse_work(&response.body)?;
                self.cache.put(SOURCE, doi, response.body).await?;
                Ok(work)
            }
            404 => Err(ScholarError::NotFound),
            429 => {
                self.defer_requests(response.retry_after).await;
                Err(ScholarError::RateLimited {
                    retry_after: response.retry_after,
                })
            }
            300..=399 => Err(unavailable("OpenAlex redirected the request")),
            _ => Err(unavailable("OpenAlex returned an unsuccessful status")),
        }
    }

    async fn request(&self, url: &Url) -> Result<FetchResponse, ScholarError> {
        self.wait_for_request_slot().await;
        self.fetch
            .get(url.as_str(), "application/json")
            .await
            .map_err(|error| match error {
                ScholarError::Unavailable { .. } => unavailable("OpenAlex HTTP request failed"),
                ScholarError::InvalidResponse { .. } => {
                    invalid_response("could not read the OpenAlex HTTP response")
                }
                other => other,
            })
    }

    async fn wait_for_request_slot(&self) {
        loop {
            let deadline = {
                let mut next_request = self.next_request.lock().await;
                let now = Instant::now();
                match *next_request {
                    Some(deadline) if deadline > now => deadline,
                    _ => {
                        *next_request = now.checked_add(self.min_interval);
                        return;
                    }
                }
            };
            // Recheck after waking in case another lookup reserved a slot or received a 429.
            sleep_until(deadline).await;
        }
    }

    async fn defer_requests(&self, retry_after: Option<Duration>) {
        let delay = retry_after.unwrap_or(DEFAULT_BACKOFF).min(MAX_BACKOFF);
        let mut next_request = self.next_request.lock().await;
        *next_request = (*next_request).max(Instant::now().checked_add(delay));
    }
}

impl ScholarlySource for OpenAlexClient {
    fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>> {
        let doi = match id {
            Identifier::Doi(doi) => doi.as_str().to_owned(),
            Identifier::Arxiv(id) => {
                format!("{ARXIV_DOI_PREFIX}{}", id.as_str().to_ascii_lowercase())
            }
        };
        Box::pin(async move { self.lookup_doi(&doi).await })
    }

    fn kind(&self) -> SourceKind {
        SOURCE
    }
}

fn request_url(doi: &str, api_key: &str) -> Result<Url, ScholarError> {
    let url_error = || unavailable("could not build the OpenAlex works URL");
    let mut url = Url::parse(WORKS_ENDPOINT).map_err(|_| url_error())?;
    url.path_segments_mut()
        .map_err(|()| url_error())?
        .push(&format!("doi:{doi}"));
    url.query_pairs_mut().append_pair("api_key", api_key);
    Ok(url)
}

fn unavailable(reason: &str) -> ScholarError {
    ScholarError::Unavailable {
        reason: reason.to_owned(),
    }
}

fn invalid_response(reason: &str) -> ScholarError {
    ScholarError::InvalidResponse {
        reason: reason.to_owned(),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Work {
    title: Option<String>,
    display_name: Option<String>,
    authorships: Option<Vec<Authorship>>,
    publication_year: Option<i32>,
    doi: Option<String>,
    ids: Option<WorkIds>,
    id: Option<String>,
    primary_location: Option<Location>,
    abstract_inverted_index: Option<BTreeMap<String, Vec<Number>>>,
    referenced_works: Option<Vec<String>>,
    best_oa_location: Option<Location>,
    locations: Option<Vec<Location>>,
}

#[derive(Deserialize)]
struct Authorship {
    author: Option<NamedEntity>,
}

#[derive(Deserialize)]
struct NamedEntity {
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct WorkIds {
    openalex: Option<String>,
    arxiv: Option<String>,
}

#[derive(Deserialize)]
struct Location {
    source: Option<NamedEntity>,
    is_oa: Option<bool>,
    pdf_url: Option<String>,
}

fn parse_work(body: &[u8]) -> Result<WorkMetadata, ScholarError> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(ScholarError::TooLarge);
    }
    let work: Work =
        serde_json::from_slice(body).map_err(|_| invalid_response("invalid OpenAlex work JSON"))?;
    let title = work
        .title
        .as_deref()
        .and_then(bounded_text)
        .or_else(|| work.display_name.as_deref().and_then(bounded_text))
        .ok_or_else(|| invalid_response("OpenAlex work has no title"))?;
    let doi = work.doi.as_deref().and_then(|raw| Doi::parse(raw).ok());
    let ids = work.ids.as_ref();
    let arxiv_id = ids
        .and_then(|ids| ids.arxiv.as_deref())
        .and_then(|raw| ArxivId::parse(raw).ok())
        .or_else(|| {
            let id = doi.as_ref()?.as_str().strip_prefix(ARXIV_DOI_PREFIX)?;
            ArxivId::parse(id).ok()
        });
    let openalex_id = ids
        .and_then(|ids| ids.openalex.as_deref())
        .and_then(short_work_id)
        .or_else(|| work.id.as_deref().and_then(short_work_id))
        .map(str::to_owned);
    let oa_pdf_url = work
        .best_oa_location
        .as_ref()
        .and_then(https_pdf_url)
        .or_else(|| {
            work.locations
                .as_deref()?
                .iter()
                .filter(|location| location.is_oa == Some(true))
                .find_map(https_pdf_url)
        })
        .map(str::to_owned);

    Ok(WorkMetadata {
        title,
        authors: work
            .authorships
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| bounded_text(entry.author?.display_name.as_deref()?))
            .take(MAX_AUTHORS)
            .collect(),
        year: work
            .publication_year
            .and_then(|year| PublicationYear::new(year, OffsetDateTime::now_utc().year()).ok())
            .map(PublicationYear::get),
        abstract_text: work
            .abstract_inverted_index
            .as_ref()
            .and_then(rebuild_abstract),
        doi,
        arxiv_id,
        openalex_id,
        venue: work
            .primary_location
            .and_then(|location| location.source)
            .and_then(|source| bounded_text(source.display_name.as_deref()?)),
        referenced_works: work
            .referenced_works
            .unwrap_or_default()
            .iter()
            .filter_map(|id| short_work_id(id))
            .take(MAX_REFERENCES)
            .map(|id| ReferencedWork {
                doi: None,
                openalex_id: Some(id.to_owned()),
                title: None,
            })
            .collect(),
        oa_pdf_url,
        source: SOURCE,
    })
}

fn bounded_text(text: &str) -> Option<String> {
    let text: String = text.trim().chars().take(MAX_TEXT_CHARS).collect();
    (!text.is_empty()).then_some(text)
}

fn short_work_id(raw: &str) -> Option<&str> {
    let id = raw.strip_prefix("https://openalex.org/").unwrap_or(raw);
    let digits = id.strip_prefix('W')?;
    (id.len() <= MAX_OPENALEX_ID_BYTES
        && !digits.is_empty()
        && digits.bytes().all(|digit| digit.is_ascii_digit()))
    .then_some(id)
}

fn https_pdf_url(location: &Location) -> Option<&str> {
    let pdf = location.pdf_url.as_deref()?;
    if pdf.len() > MAX_PDF_URL_BYTES || !pdf.starts_with("https://") {
        return None;
    }
    let url = Url::parse(pdf).ok()?;
    (url.username().is_empty() && url.password().is_none()).then_some(pdf)
}

fn rebuild_abstract(index: &BTreeMap<String, Vec<Number>>) -> Option<String> {
    let mut words = Vec::new();
    for (word, positions) in index {
        let word = word.trim();
        if word.is_empty() {
            continue;
        }
        for position in positions
            .iter()
            .filter_map(Number::as_u64)
            .filter_map(|position| usize::try_from(position).ok())
            .filter(|&position| position < MAX_ABSTRACT_POSITIONS)
        {
            if position >= words.len() {
                words.resize(position + 1, None);
            }
            if let Some(slot) = words.get_mut(position) {
                slot.get_or_insert(word);
            }
        }
    }

    let mut text = String::new();
    let mut remaining = MAX_ABSTRACT_CHARS;
    for word in words.into_iter().flatten() {
        if !text.is_empty() {
            if remaining <= 1 {
                break;
            }
            text.push(' ');
            remaining -= 1;
        }
        for character in word.chars().take(remaining) {
            text.push(character);
            remaining -= 1;
        }
        if remaining == 0 {
            break;
        }
    }
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, error::Error, sync::Mutex as StdMutex};

    use domain::values::parse_identifier;
    use futures::future::ready;
    use serde_json::json;

    use super::*;
    use crate::{
        MemoryCache,
        fixture::{FixtureFetch, FixtureScholarlySource},
    };

    const BERT_DOI: &str = "10.18653/v1/n19-1423";
    const ATTENTION_DOI: &str = "10.48550/arxiv.1706.03762";
    const MISSING_DOI: &str = "10.9999/paper-graph-does-not-exist";
    const TEST_KEY: &str = "fake-openalex-key+&=";
    const WORK_BODY: &[u8] = br#"{"title":"A recorded work"}"#;

    #[derive(Default)]
    struct ScriptedFetch {
        responses: StdMutex<VecDeque<Result<FetchResponse, ScholarError>>>,
        requests: StdMutex<Vec<(Instant, String)>>,
    }

    impl ScriptedFetch {
        fn new(responses: impl IntoIterator<Item = Result<FetchResponse, ScholarError>>) -> Self {
            Self {
                responses: StdMutex::new(responses.into_iter().collect()),
                ..Self::default()
            }
        }
    }

    impl Fetch for ScriptedFetch {
        fn get(
            &self,
            url: &str,
            accept: &str,
        ) -> BoxFuture<'_, Result<FetchResponse, ScholarError>> {
            assert_eq!(accept, "application/json");
            self.requests
                .lock()
                .expect("request lock")
                .push((Instant::now(), url.to_owned()));
            let response = self
                .responses
                .lock()
                .expect("response lock")
                .pop_front()
                .expect("unexpected request");
            Box::pin(ready(response))
        }
    }

    fn response(status: u16, body: &[u8], retry_after: Option<Duration>) -> FetchResponse {
        FetchResponse {
            status,
            body: body.to_vec(),
            retry_after,
        }
    }

    fn client(fetch: Arc<dyn Fetch>, cache: Arc<MemoryCache>) -> OpenAlexClient {
        let mut client = OpenAlexClient::new(fetch, cache, Some(TEST_KEY.to_owned()));
        client.min_interval = Duration::ZERO;
        client
    }

    #[tokio::test]
    async fn recorded_works_match_fixture_metadata_and_find_oa_pdfs() -> Result<(), Box<dyn Error>>
    {
        let client = client(Arc::new(FixtureFetch), Arc::new(MemoryCache::default()));
        assert_eq!(client.kind(), SourceKind::OpenAlex);

        for (input, doi, arxiv, openalex, count) in [
            (BERT_DOI, BERT_DOI, "1810.04805", "W2963341956", 50),
            ("1706.03762", ATTENTION_DOI, "1706.03762", "W2626778328", 94),
        ] {
            let id = parse_identifier(input)?;
            let expected = FixtureScholarlySource.lookup(&id).await?;
            let expected_arxiv = FixtureScholarlySource
                .lookup(&parse_identifier(arxiv)?)
                .await?;
            let work = client.lookup(&id).await?;

            assert_eq!(work.source, SourceKind::OpenAlex);
            assert_eq!(work.title, expected.title);
            assert_eq!(work.year, expected.year);
            assert_eq!(work.doi.as_ref().map(Doi::as_str), Some(doi));
            assert_eq!(work.arxiv_id, expected_arxiv.arxiv_id);
            assert_eq!(work.openalex_id.as_deref(), Some(openalex));
            assert_eq!(
                work.oa_pdf_url,
                Some(format!("https://arxiv.org/pdf/{arxiv}"))
            );
            assert_eq!(
                work.oa_pdf_url.as_deref().map(ArxivId::parse),
                expected_arxiv.oa_pdf_url.as_deref().map(ArxivId::parse)
            );
            assert_eq!(work.referenced_works.len(), count);
            assert!(
                work.referenced_works
                    .starts_with(&expected.referenced_works)
            );
            assert!(work.referenced_works.iter().all(|reference| {
                reference
                    .openalex_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with('W'))
                    && reference.doi.is_none()
                    && reference.title.is_none()
            }));
        }
        Ok(())
    }

    #[tokio::test]
    async fn recorded_404_returns_not_found_without_caching() -> Result<(), Box<dyn Error>> {
        let cache = Arc::new(MemoryCache::default());
        let client = client(Arc::new(FixtureFetch), Arc::clone(&cache));
        let id = parse_identifier(MISSING_DOI)?;

        assert_eq!(client.lookup(&id).await, Err(ScholarError::NotFound));
        assert_eq!(cache.get(SOURCE, MISSING_DOI).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn missing_key_disables_even_cached_lookups() -> Result<(), Box<dyn Error>> {
        let cache = Arc::new(MemoryCache::default());
        cache.put(SOURCE, BERT_DOI, WORK_BODY.to_vec()).await?;
        let fetch = Arc::new(ScriptedFetch::default());

        for api_key in [None, Some("  ".to_owned())] {
            let client = OpenAlexClient::new(fetch.clone(), cache.clone(), api_key);
            for input in [BERT_DOI, "1706.03762"] {
                assert_eq!(
                    client.lookup(&parse_identifier(input)?).await,
                    Err(unavailable("OpenAlex API key not configured"))
                );
            }
        }
        assert!(fetch.requests.lock().expect("request lock").is_empty());
        Ok(())
    }

    #[tokio::test]
    async fn cache_uses_the_same_doi_for_both_inputs_and_excludes_the_key()
    -> Result<(), Box<dyn Error>> {
        let fetch = Arc::new(ScriptedFetch::new([Ok(response(200, WORK_BODY, None))]));
        let cache = Arc::new(MemoryCache::default());
        let client = client(fetch.clone(), Arc::clone(&cache));
        let work = client.lookup(&parse_identifier("1706.03762v7")?).await?;

        let other_client =
            OpenAlexClient::new(fetch.clone(), cache.clone(), Some("other-key".to_owned()));
        let doi = parse_identifier("https://doi.org/10.48550/ARXIV.1706.03762")?;
        assert_eq!(other_client.lookup(&doi).await?, work);
        assert_eq!(
            cache.get(SOURCE, ATTENTION_DOI).await?,
            Some(WORK_BODY.to_vec())
        );
        assert!(!format!("{client:?}").contains("fake-openalex-key"));

        let requests = fetch.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 1);
        if let Some((_, url)) = requests.first() {
            let url = Url::parse(url)?;
            assert_eq!(url.host_str(), Some("api.openalex.org"));
            assert_eq!(url.path(), "/works/doi:10.48550%2Farxiv.1706.03762");
            assert!(url.query_pairs().eq([("api_key".into(), TEST_KEY.into())]));
        }
        Ok(())
    }

    #[tokio::test]
    async fn transport_errors_omit_the_request_url_and_key() -> Result<(), Box<dyn Error>> {
        let id = parse_identifier(BERT_DOI)?;
        let url = request_url(BERT_DOI, TEST_KEY)?;
        let fetch = Arc::new(ScriptedFetch::new([
            Err(unavailable(url.as_str())),
            Err(invalid_response(url.as_str())),
        ]));
        let client = client(fetch, Arc::new(MemoryCache::default()));

        for expected in [
            unavailable("OpenAlex HTTP request failed"),
            invalid_response("could not read the OpenAlex HTTP response"),
        ] {
            assert_eq!(client.lookup(&id).await, Err(expected));
        }
        Ok(())
    }

    #[tokio::test]
    async fn retries_a_429_after_the_delay_and_caches_the_success() -> Result<(), Box<dyn Error>> {
        let delay = Duration::from_millis(10);
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(429, b"rate limited", Some(delay))),
            Ok(response(200, WORK_BODY, None)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = client(fetch.clone(), Arc::clone(&cache));
        let id = parse_identifier(BERT_DOI)?;

        let work = client.lookup(&id).await?;
        assert_eq!(work.title, "A recorded work");
        assert_eq!(cache.get(SOURCE, BERT_DOI).await?, Some(WORK_BODY.to_vec()));
        let requests = fetch.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 2);
        if let [(first, url), (second, retry_url)] = requests.as_slice() {
            assert_eq!(url, retry_url);
            assert!(second.duration_since(*first) >= delay);
        }
        Ok(())
    }

    #[tokio::test]
    async fn returns_the_second_429_and_never_caches_it() -> Result<(), Box<dyn Error>> {
        let retry_after = Some(Duration::from_secs(120));
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(429, WORK_BODY, Some(Duration::ZERO))),
            Ok(response(429, WORK_BODY, retry_after)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = client(fetch.clone(), Arc::clone(&cache));
        let id = parse_identifier(BERT_DOI)?;
        let before = Instant::now();

        assert_eq!(
            client.lookup(&id).await,
            Err(ScholarError::RateLimited { retry_after })
        );
        assert_eq!(cache.get(SOURCE, BERT_DOI).await?, None);
        assert_eq!(fetch.requests.lock().expect("request lock").len(), 2);
        let deadline = *client.next_request.lock().await;
        assert!(deadline >= before.checked_add(MAX_BACKOFF));
        assert!(deadline <= Instant::now().checked_add(MAX_BACKOFF));
        Ok(())
    }

    #[tokio::test]
    async fn missing_retry_after_uses_the_default_backoff() {
        let client = client(
            Arc::new(ScriptedFetch::default()),
            Arc::new(MemoryCache::default()),
        );
        let before = Instant::now();
        client.defer_requests(None).await;
        let deadline = *client.next_request.lock().await;
        assert!(deadline >= before.checked_add(DEFAULT_BACKOFF));
        assert!(deadline <= Instant::now().checked_add(DEFAULT_BACKOFF));
    }

    #[tokio::test]
    async fn concurrent_lookups_share_the_request_interval() -> Result<(), Box<dyn Error>> {
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(200, WORK_BODY, None)),
            Ok(response(200, WORK_BODY, None)),
        ]));
        let mut client = OpenAlexClient::new(
            fetch.clone(),
            Arc::new(MemoryCache::default()),
            Some(TEST_KEY.to_owned()),
        );
        assert_eq!(client.min_interval, Duration::from_millis(100));
        client.min_interval = Duration::from_millis(10);
        let first_id = parse_identifier(BERT_DOI)?;
        let second_id = parse_identifier(ATTENTION_DOI)?;

        let (first, second) = tokio::join!(client.lookup(&first_id), client.lookup(&second_id));
        assert_eq!(first?, second?);
        let requests = fetch.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 2);
        if let [(first, _), (second, _)] = requests.as_slice() {
            assert!(second.duration_since(*first) >= client.min_interval);
        }
        Ok(())
    }

    #[tokio::test]
    async fn redirects_server_errors_and_invalid_json_do_not_enter_the_cache()
    -> Result<(), Box<dyn Error>> {
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(302, WORK_BODY, None)),
            Ok(response(503, WORK_BODY, None)),
            Ok(response(200, b"{", None)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = client(fetch.clone(), Arc::clone(&cache));
        let id = parse_identifier(BERT_DOI)?;

        for expected in [
            unavailable("OpenAlex redirected the request"),
            unavailable("OpenAlex returned an unsuccessful status"),
            invalid_response("invalid OpenAlex work JSON"),
        ] {
            assert_eq!(client.lookup(&id).await, Err(expected));
            assert_eq!(cache.get(SOURCE, BERT_DOI).await?, None);
        }
        assert_eq!(fetch.requests.lock().expect("request lock").len(), 3);
        Ok(())
    }

    #[test]
    fn reconstructs_abstract_in_order_and_ignores_absurd_positions() -> Result<(), ScholarError> {
        let work = parse_work(
            br#"{
            "display_name": "Fallback title",
            "abstract_inverted_index": {
                "later": [1], "first": [0, 2], "ignored": [4000000000, -1, 0.5]
            }
        }"#,
        )?;
        assert_eq!(work.title, "Fallback title");
        assert_eq!(work.abstract_text.as_deref(), Some("first later first"));
        let work = parse_work(br#"{"title":"T","abstract_inverted_index":{"word":[4000000000]}}"#)?;
        assert_eq!(work.abstract_text, None);
        Ok(())
    }

    #[test]
    fn validates_identifiers_and_selects_the_first_eligible_pdf() -> Result<(), Box<dyn Error>> {
        let mut body = json!({
            "title": "Title",
            "doi": "not-a-doi",
            "publication_year": 1899,
            "id": "https://openalex.org/W123",
            "ids": {"arxiv": "not-an-arxiv-id", "openalex": "https://example.org/W456"},
            "primary_location": {"source": {"display_name": "A venue"}},
            "best_oa_location": {"pdf_url": "http://example.org/best.pdf"},
            "locations": [
                {"is_oa": false, "pdf_url": "https://example.org/closed.pdf"},
                {"is_oa": true, "pdf_url": "http://example.org/insecure.pdf"},
                {"is_oa": true, "pdf_url": "https://example.org/first.pdf"},
                {"is_oa": true, "pdf_url": "https://example.org/second.pdf"}
            ],
            "referenced_works": ["https://openalex.org/W456", "https://example.org/W789"],
            "ignored_field": true
        });
        let work = parse_work(&serde_json::to_vec(&body)?)?;
        assert_eq!(work.doi, None);
        assert_eq!(work.arxiv_id, None);
        assert_eq!(work.year, None);
        assert_eq!(work.openalex_id.as_deref(), Some("W123"));
        assert_eq!(work.venue.as_deref(), Some("A venue"));
        assert_eq!(
            work.oa_pdf_url.as_deref(),
            Some("https://example.org/first.pdf")
        );
        assert_eq!(
            work.referenced_works,
            [ReferencedWork {
                doi: None,
                openalex_id: Some("W456".to_owned()),
                title: None,
            }]
        );
        body["best_oa_location"]["pdf_url"] = json!("https://example.org/best.pdf");
        let work = parse_work(&serde_json::to_vec(&body)?)?;
        assert_eq!(
            work.oa_pdf_url.as_deref(),
            Some("https://example.org/best.pdf")
        );
        Ok(())
    }

    #[test]
    fn rejects_missing_titles_and_limits_metadata_size() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            parse_work(br#"{"title":"  "}"#),
            Err(invalid_response("OpenAlex work has no title"))
        );
        let long_word = "é".repeat(MAX_ABSTRACT_CHARS + 1);
        let body = json!({
            "title": "é".repeat(MAX_TEXT_CHARS + 1),
            "authorships": vec![json!({"author": {"display_name": "A"}}); MAX_AUTHORS + 1],
            "referenced_works": vec!["https://openalex.org/W123"; MAX_REFERENCES + 1],
            "abstract_inverted_index": {long_word: [0]}
        });
        let work = parse_work(&serde_json::to_vec(&body)?)?;
        assert_eq!(work.title.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(work.authors.len(), MAX_AUTHORS);
        assert_eq!(work.referenced_works.len(), MAX_REFERENCES);
        assert_eq!(
            work.abstract_text
                .as_deref()
                .map(|text| text.chars().count()),
            Some(MAX_ABSTRACT_CHARS)
        );
        Ok(())
    }
}
