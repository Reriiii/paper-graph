//! Crossref metadata, references, and candidate PDF links.

use std::{borrow::Cow, fmt, sync::Arc, time::Duration};

use domain::values::{Doi, Identifier, PublicationYear};
use futures::future::BoxFuture;
use reqwest::Url;
use serde_json::Value;
use time::OffsetDateTime;
use tokio::{
    sync::Mutex,
    task::spawn_blocking,
    time::{Instant, sleep_until},
};

use crate::{
    CacheBackend, Fetch, FetchResponse, MAX_RESPONSE_BYTES, ReferencedWork, ScholarError,
    ScholarlySource, SourceKind, WorkMetadata, checked_url,
};

const SOURCE: SourceKind = SourceKind::Crossref;
const WORKS_ENDPOINT: &str = "https://api.crossref.org/works";
const REQUEST_INTERVAL: Duration = Duration::from_secs(3);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const MAX_TITLE_CHARS: usize = 1_000;
const MAX_ABSTRACT_CHARS: usize = 20_000;
const MAX_AUTHOR_CHARS: usize = 500;
const MAX_AUTHORS: usize = 500;
const MAX_REFERENCES: usize = 5_000;
const MAX_PDF_URL_BYTES: usize = 4_096;

/// Looks up works by DOI with a three-second request interval (about 100 requests per five minutes).
///
/// arXiv identifiers return [`ScholarError::NotFound`].
pub struct CrossrefClient {
    fetch: Arc<dyn Fetch>,
    cache: Arc<dyn CacheBackend>,
    mailto: Option<String>,
    next_request: Mutex<Option<Instant>>,
}

impl fmt::Debug for CrossrefClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CrossrefClient")
            .finish_non_exhaustive()
    }
}

impl CrossrefClient {
    /// Creates a client with the supplied transport, cache, and optional contact email.
    ///
    /// A nonblank `scholarly.crossref_mailto` setting enables Crossref's polite pool.
    #[must_use]
    pub fn new(
        fetch: Arc<dyn Fetch>,
        cache: Arc<dyn CacheBackend>,
        mailto: Option<String>,
    ) -> Self {
        Self {
            fetch,
            cache,
            mailto: mailto.filter(|address| !address.trim().is_empty()),
            next_request: Mutex::new(None),
        }
    }

    async fn lookup_doi(&self, doi: &str) -> Result<WorkMetadata, ScholarError> {
        let (body, from_cache) = match self.cache.get(SOURCE, doi).await? {
            Some(body) => (body, true),
            None => (self.fetch_body(doi).await?, false),
        };
        let (body, work) = spawn_blocking(move || parse_work(&body).map(|work| (body, work)))
            .await
            .map_err(|_| unavailable("could not process the Crossref response"))??;
        if !from_cache {
            self.cache.put(SOURCE, doi, body).await?;
        }
        Ok(work)
    }

    async fn fetch_body(&self, doi: &str) -> Result<Vec<u8>, ScholarError> {
        let url = request_url(doi, self.mailto.as_deref())?;
        let mut response = self.request(&url).await?;
        if response.status == 429 {
            self.defer_requests(response.retry_after).await;
            response = self.request(&url).await?;
        }

        match response.status {
            200..=299 => Ok(response.body),
            404 => Err(ScholarError::NotFound),
            429 => {
                self.defer_requests(response.retry_after).await;
                Err(ScholarError::RateLimited {
                    retry_after: response.retry_after,
                })
            }
            300..=399 => Err(unavailable("Crossref returned an unexpected redirect")),
            _ => Err(unavailable("Crossref returned an unsuccessful status")),
        }
    }

    async fn request(&self, url: &Url) -> Result<FetchResponse, ScholarError> {
        self.wait_for_request_slot().await;
        self.fetch
            .get(url.as_str(), "application/json")
            .await
            .map_err(|error| match error {
                ScholarError::Unavailable { .. } => unavailable("Crossref HTTP request failed"),
                ScholarError::InvalidResponse { .. } => {
                    invalid_response("could not read the Crossref HTTP response")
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
                        *next_request = now.checked_add(REQUEST_INTERVAL);
                        return;
                    }
                }
            };
            // Recheck after waking because another lookup may have reserved a slot.
            sleep_until(deadline).await;
        }
    }

    async fn defer_requests(&self, retry_after: Option<Duration>) {
        let delay = retry_after.unwrap_or(REQUEST_INTERVAL).min(MAX_BACKOFF);
        let mut next_request = self.next_request.lock().await;
        *next_request = (*next_request).max(Instant::now().checked_add(delay));
    }
}

impl ScholarlySource for CrossrefClient {
    fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>> {
        let id = match id {
            Identifier::Doi(doi) => Some(doi.clone()),
            Identifier::Arxiv(_) => None,
        };
        Box::pin(async move {
            let doi = id.ok_or(ScholarError::NotFound)?;
            self.lookup_doi(doi.as_str()).await
        })
    }

    fn kind(&self) -> SourceKind {
        SOURCE
    }
}

fn request_url(doi: &str, mailto: Option<&str>) -> Result<Url, ScholarError> {
    let url_error = || unavailable("could not build the Crossref works URL");
    let mut url = Url::parse(WORKS_ENDPOINT).map_err(|_| url_error())?;
    url.path_segments_mut().map_err(|()| url_error())?.push(doi);
    if let Some(mailto) = mailto {
        url.query_pairs_mut().append_pair("mailto", mailto);
    }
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

fn parse_work(body: &[u8]) -> Result<WorkMetadata, ScholarError> {
    if body.len() > MAX_RESPONSE_BYTES {
        return Err(ScholarError::TooLarge);
    }
    let envelope: Value =
        serde_json::from_slice(body).map_err(|_| invalid_response("invalid Crossref work JSON"))?;
    let message = envelope
        .get("message")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid_response("Crossref response has no work message"))?;
    let title = first_title(message.get("title"))
        .ok_or_else(|| invalid_response("Crossref work has no title"))?;
    let current_year = OffsetDateTime::now_utc().year();
    let year = ["issued", "published-print", "published-online"]
        .iter()
        .filter_map(|date| message.get(*date))
        .find_map(|date| {
            let year = date.get("date-parts")?.get(0)?.get(0)?.as_i64()?;
            PublicationYear::new(i32::try_from(year).ok()?, current_year).ok()
        });

    Ok(WorkMetadata {
        title,
        authors: entries(message.get("author"))
            .filter_map(author_name)
            .take(MAX_AUTHORS)
            .collect(),
        year: year.map(PublicationYear::get),
        abstract_text: message
            .get("abstract")
            .and_then(Value::as_str)
            .and_then(strip_jats),
        doi: message
            .get("DOI")
            .and_then(Value::as_str)
            .and_then(|raw| Doi::parse(raw).ok()),
        arxiv_id: None,
        openalex_id: None,
        venue: first_title(message.get("container-title")),
        referenced_works: entries(message.get("reference"))
            .filter_map(referenced_work)
            .take(MAX_REFERENCES)
            .collect(),
        oa_pdf_url: entries(message.get("link")).find_map(https_pdf_url),
        source: SOURCE,
    })
}

fn entries(field: Option<&Value>) -> impl Iterator<Item = &Value> {
    field.and_then(Value::as_array).into_iter().flatten()
}

fn first_title(field: Option<&Value>) -> Option<String> {
    bounded_text(field?.get(0)?.as_str()?, MAX_TITLE_CHARS)
}

fn bounded_text(text: &str, limit: usize) -> Option<String> {
    let text: String = text.trim().chars().take(limit).collect();
    (!text.is_empty()).then_some(text)
}

fn author_name(author: &Value) -> Option<String> {
    let name_part = |key| {
        author
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
    };
    match (name_part("given"), name_part("family")) {
        ("", "") => bounded_text(author.get("name")?.as_str()?, MAX_AUTHOR_CHARS),
        ("", name) | (name, "") => bounded_text(name, MAX_AUTHOR_CHARS),
        (given, family) => Some(
            given
                .chars()
                .chain(std::iter::once(' '))
                .chain(family.chars())
                .take(MAX_AUTHOR_CHARS)
                .collect(),
        ),
    }
}

fn referenced_work(reference: &Value) -> Option<ReferencedWork> {
    let doi = reference
        .get("DOI")
        .and_then(Value::as_str)
        .and_then(|raw| Doi::parse(raw).ok());
    let title = reference
        .get("article-title")
        .and_then(Value::as_str)
        .and_then(|text| bounded_text(text, MAX_TITLE_CHARS));
    (doi.is_some() || title.is_some()).then_some(ReferencedWork {
        doi,
        openalex_id: None,
        title,
    })
}

fn https_pdf_url(link: &Value) -> Option<String> {
    if link.get("content-type")?.as_str()? != "application/pdf" {
        return None;
    }
    let pdf = link.get("URL")?.as_str()?;
    if pdf.len() > MAX_PDF_URL_BYTES {
        return None;
    }
    // The downloader still validates DNS, redirects, and the PDF contents.
    checked_url(pdf).ok()?;
    Some(pdf.to_owned())
}

fn strip_jats(mut input: &str) -> Option<String> {
    let mut text = String::new();
    while let Some((plain, markup)) = input.split_once('<') {
        text.push_str(&decode_xml_text(plain));
        if let Some(comment) = markup.strip_prefix("!--") {
            let (_, rest) = comment.split_once("-->")?;
            input = rest;
        } else if let Some(cdata) = markup.strip_prefix("![CDATA[") {
            let (literal, rest) = cdata.split_once("]]>")?;
            text.push_str(literal);
            input = rest;
        } else if markup.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            let (tag, rest) = split_tag(markup)?;
            let name = tag
                .trim_start_matches('/')
                .split(|c: char| c.is_ascii_whitespace() || c == '/')
                .next()?
                .rsplit(':')
                .next()?;
            if matches!(name, "p" | "title" | "sec" | "list-item" | "break" | "br")
                && !text.is_empty()
                && !text.ends_with(char::is_whitespace)
            {
                text.push(' ');
            }
            input = rest;
        } else {
            text.push('<');
            input = markup;
        }
    }
    text.push_str(&decode_xml_text(input));
    bounded_text(&text, MAX_ABSTRACT_CHARS)
}

fn decode_xml_text(text: &str) -> Cow<'_, str> {
    quick_xml::escape::unescape(text).unwrap_or(Cow::Borrowed(text))
}

fn split_tag(markup: &str) -> Option<(&str, &str)> {
    // A quoted attribute can contain a greater-than sign.
    let mut quote = None;
    let end = markup.find(|c| match (quote, c) {
        (None, '\'' | '"') => {
            quote = Some(c);
            false
        }
        (Some(delimiter), c) if delimiter == c => {
            quote = None;
            false
        }
        (None, '>') => true,
        _ => false,
    })?;
    let (tag, rest) = markup.split_at(end);
    Some((tag, rest.strip_prefix('>')?))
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
    const MISSING_DOI: &str = "10.9999/paper-graph-does-not-exist";
    const MAILTO: &str = "ops@example.invalid";
    const WORK_BODY: &[u8] = br#"{"message":{"title":["A recorded work"]}}"#;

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

    #[tokio::test]
    async fn recorded_bert_work_matches_fixture_metadata() -> Result<(), Box<dyn Error>> {
        let client = CrossrefClient::new(
            Arc::new(FixtureFetch),
            Arc::new(MemoryCache::default()),
            Some(MAILTO.to_owned()),
        );
        let id = parse_identifier(BERT_DOI)?;
        let expected = FixtureScholarlySource.lookup(&id).await?;
        let work = client.lookup(&id).await?;

        // The handwritten fixture's reference IDs come from OpenAlex. This
        // recorded Crossref response has zero deposited references.
        assert!(work.referenced_works.is_empty());
        assert_eq!(
            work,
            WorkMetadata {
                referenced_works: Vec::new(),
                ..expected
            }
        );
        assert_eq!(client.kind(), SourceKind::Crossref);
        Ok(())
    }

    #[tokio::test]
    async fn recorded_plain_text_404_is_not_found_and_is_never_cached() -> Result<(), Box<dyn Error>>
    {
        let cache = Arc::new(MemoryCache::default());
        let client = CrossrefClient::new(Arc::new(FixtureFetch), cache.clone(), None);
        let id = parse_identifier(MISSING_DOI)?;

        assert_eq!(client.lookup(&id).await, Err(ScholarError::NotFound));
        assert_eq!(cache.get(SOURCE, MISSING_DOI).await?, None);
        Ok(())
    }

    #[tokio::test]
    async fn arxiv_id_returns_not_found_without_fetching() -> Result<(), Box<dyn Error>> {
        let client = CrossrefClient::new(
            Arc::new(ScriptedFetch::default()),
            Arc::new(MemoryCache::default()),
            None,
        );
        let id = parse_identifier("1810.04805v2")?;
        assert_eq!(client.lookup(&id).await, Err(ScholarError::NotFound));
        Ok(())
    }

    #[tokio::test]
    async fn requests_percent_encode_the_doi_and_add_only_configured_mailto()
    -> Result<(), Box<dyn Error>> {
        let id = parse_identifier("10.1234/SICI<>#?")?;
        for mailto in [None, Some(""), Some("  "), Some(MAILTO)] {
            let fetch = Arc::new(ScriptedFetch::new([Ok(response(200, WORK_BODY, None))]));
            let client = CrossrefClient::new(
                fetch.clone(),
                Arc::new(MemoryCache::default()),
                mailto.map(str::to_owned),
            );
            client.lookup(&id).await?;
            assert!(!format!("{client:?}").contains(MAILTO));
            let requests = fetch.requests.lock().expect("request lock");
            let [(_, url)] = requests.as_slice() else {
                panic!("expected exactly one request");
            };
            let url = Url::parse(url)?;
            assert_eq!(url.host_str(), Some("api.crossref.org"));
            assert_eq!(url.path(), "/works/10.1234%2Fsici%3C%3E%23%3F");
            assert_eq!(url.fragment(), None);
            if mailto == Some(MAILTO) {
                assert!(url.query_pairs().eq([("mailto".into(), MAILTO.into())]));
            } else {
                assert_eq!(url.query(), None);
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn cache_uses_a_canonical_doi_across_mailto_configurations() -> Result<(), Box<dyn Error>>
    {
        let fetch = Arc::new(ScriptedFetch::new([Ok(response(200, WORK_BODY, None))]));
        let cache = Arc::new(MemoryCache::default());
        let client = CrossrefClient::new(fetch.clone(), cache.clone(), Some(MAILTO.to_owned()));
        let input = parse_identifier("https://doi.org/10.18653/v1/N19-1423")?;
        let work = client.lookup(&input).await?;

        let cached_client = CrossrefClient::new(fetch.clone(), cache.clone(), None);
        assert_eq!(
            cached_client.lookup(&parse_identifier(BERT_DOI)?).await?,
            work
        );
        assert_eq!(cache.get(SOURCE, BERT_DOI).await?, Some(WORK_BODY.to_vec()));
        assert_eq!(fetch.requests.lock().expect("request lock").len(), 1);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn transport_errors_omit_the_request_url_and_mailto() -> Result<(), Box<dyn Error>> {
        let url = request_url(BERT_DOI, Some(MAILTO))?;
        let fetch = Arc::new(ScriptedFetch::new([
            Err(unavailable(url.as_str())),
            Err(invalid_response(url.as_str())),
        ]));
        let client = CrossrefClient::new(
            fetch,
            Arc::new(MemoryCache::default()),
            Some(MAILTO.to_owned()),
        );
        let id = parse_identifier(BERT_DOI)?;

        assert_eq!(
            client.lookup(&id).await,
            Err(unavailable("Crossref HTTP request failed"))
        );
        assert_eq!(
            client.lookup(&id).await,
            Err(invalid_response(
                "could not read the Crossref HTTP response"
            ))
        );
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn redirects_server_errors_and_invalid_successes_are_never_cached()
    -> Result<(), Box<dyn Error>> {
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(302, WORK_BODY, None)),
            Ok(response(503, WORK_BODY, None)),
            Ok(response(200, b"not JSON", None)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = CrossrefClient::new(fetch, cache.clone(), None);
        let id = parse_identifier(BERT_DOI)?;

        for expected in [
            unavailable("Crossref returned an unexpected redirect"),
            unavailable("Crossref returned an unsuccessful status"),
            invalid_response("invalid Crossref work JSON"),
        ] {
            assert_eq!(client.lookup(&id).await, Err(expected));
            assert_eq!(cache.get(SOURCE, BERT_DOI).await?, None);
        }
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn retries_a_429_after_the_delay_and_caches_the_success() -> Result<(), Box<dyn Error>> {
        let delay = Duration::from_secs(8);
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(429, b"rate limited", Some(delay))),
            Ok(response(200, WORK_BODY, None)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = CrossrefClient::new(fetch.clone(), cache.clone(), None);

        assert_eq!(
            client.lookup(&parse_identifier(BERT_DOI)?).await?.title,
            "A recorded work"
        );
        assert_eq!(cache.get(SOURCE, BERT_DOI).await?, Some(WORK_BODY.to_vec()));
        let requests = fetch.requests.lock().expect("request lock");
        let [(first, url), (second, retry_url)] = requests.as_slice() else {
            panic!("expected one request and one retry");
        };
        assert_eq!(url, retry_url);
        assert_eq!(second.duration_since(*first), delay);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn caps_the_backoff_and_returns_the_second_429_without_caching()
    -> Result<(), Box<dyn Error>> {
        let retry_after = Some(Duration::from_secs(120));
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(429, WORK_BODY, retry_after)),
            Ok(response(429, WORK_BODY, retry_after)),
        ]));
        let cache = Arc::new(MemoryCache::default());
        let client = CrossrefClient::new(fetch.clone(), cache.clone(), None);
        let id = parse_identifier(BERT_DOI)?;

        assert_eq!(
            client.lookup(&id).await,
            Err(ScholarError::RateLimited { retry_after })
        );
        assert_eq!(cache.get(SOURCE, BERT_DOI).await?, None);
        let requests = fetch.requests.lock().expect("request lock");
        let [(first, _), (second, _)] = requests.as_slice() else {
            panic!("expected one request and one retry");
        };
        assert_eq!(second.duration_since(*first), MAX_BACKOFF);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_lookups_and_retries_share_the_three_second_interval()
    -> Result<(), Box<dyn Error>> {
        let fetch = Arc::new(ScriptedFetch::new([
            Ok(response(429, b"", None)),
            Ok(response(404, b"", None)),
            Ok(response(404, b"", None)),
        ]));
        let client = CrossrefClient::new(fetch.clone(), Arc::new(MemoryCache::default()), None);
        let first = parse_identifier(BERT_DOI)?;
        let second = parse_identifier(MISSING_DOI)?;
        let (first, second) = tokio::join!(client.lookup(&first), client.lookup(&second));

        assert_eq!(first, Err(ScholarError::NotFound));
        assert_eq!(second, Err(ScholarError::NotFound));
        let requests = fetch.requests.lock().expect("request lock");
        assert_eq!(requests.len(), 3);
        for (first, second) in requests.iter().zip(requests.iter().skip(1)) {
            assert_eq!(second.0.duration_since(first.0), Duration::from_secs(3));
        }
        Ok(())
    }

    #[test]
    fn parses_jats_abstract_authors_references_and_https_pdf() -> Result<(), ScholarError> {
        let work = parse_work(
            br#"{"message":{
                "title":["Main title","Alternate title"],
                "author":[{"given":"Ada","family":"Lovelace"},{"name":"Research Lab"},
                          {"family":"Anonymous"},null],
                "issued":{"date-parts":[[2020,12]]},
                "published-print":{"date-parts":[[2021]]},
                "container-title":["Journal of Examples","Alternate venue"],
                "DOI":"https://doi.org/10.1234/WORK",
                "abstract":"<jats:abstract><jats:title>Abstract</jats:title><jats:p id='a>b'>H<jats:sub>2</jats:sub>O &amp; water<!-- > hidden --></jats:p><jats:p><![CDATA[Result: 2 > 1]]>.</jats:p></jats:abstract>",
                "reference":[{"DOI":"doi:10.1234/REF","article-title":"Reference title"},
                             {"DOI":"invalid","article-title":"Title only"},
                             {"DOI":"10.1234/REF2"},{"DOI":"invalid"},null],
                "link":[{"URL":"http://example.invalid/insecure.pdf","content-type":"application/pdf"},
                        {"URL":"https://example.invalid/article","content-type":"text/html"},
                        {"URL":"https://127.0.0.1/private.pdf","content-type":"application/pdf"},
                        {"URL":"https://example.invalid/paper.pdf","content-type":"application/pdf"}]
            }}"#,
        )?;

        assert_eq!(work.title, "Main title");
        assert_eq!(work.authors, ["Ada Lovelace", "Research Lab", "Anonymous"]);
        assert_eq!(work.year, Some(2020));
        assert_eq!(work.venue.as_deref(), Some("Journal of Examples"));
        assert_eq!(work.doi.as_ref().map(Doi::as_str), Some("10.1234/work"));
        assert_eq!(
            work.abstract_text.as_deref(),
            Some("Abstract H2O & water Result: 2 > 1.")
        );
        let references: Vec<_> = work
            .referenced_works
            .iter()
            .map(|reference| {
                (
                    reference.doi.as_ref().map(Doi::as_str),
                    reference.title.as_deref(),
                    reference.openalex_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            references,
            [
                (Some("10.1234/ref"), Some("Reference title"), None),
                (None, Some("Title only"), None),
                (Some("10.1234/ref2"), None, None)
            ]
        );
        assert_eq!(
            work.oa_pdf_url.as_deref(),
            Some("https://example.invalid/paper.pdf")
        );
        Ok(())
    }

    #[test]
    fn falls_back_to_valid_print_then_online_year() -> Result<(), Box<dyn Error>> {
        for (issued, print, online, expected) in [
            (1899, Some(2020), Some(2021), Some(2020)),
            (1899, None, Some(2021), Some(2021)),
            (1899, None, Some(1899), None),
        ] {
            let body = serde_json::to_vec(&json!({"message": {
                "title": ["Work"],
                "issued": {"date-parts": [[issued]]},
                "published-print": {"date-parts": [[print]]},
                "published-online": {"date-parts": [[online]]},
                "author": true,
                "abstract": 3,
                "DOI": "not a doi",
                "container-title": [null],
                "unknown-field": {"ignored": true}
            }}))?;
            let work = parse_work(&body)?;
            assert_eq!(work.year, expected);
            assert!(work.authors.is_empty());
            assert!(work.referenced_works.is_empty());
            assert_eq!(work.abstract_text, None);
            assert_eq!(work.doi, None);
            assert_eq!(work.venue, None);
            assert_eq!(work.oa_pdf_url, None);
        }
        Ok(())
    }

    #[test]
    fn enforces_response_and_metadata_limits_and_requires_a_title() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            parse_work(&vec![0; MAX_RESPONSE_BYTES + 1]),
            Err(ScholarError::TooLarge)
        );
        for body in [
            br#"{"message":{}}"#.as_slice(),
            br#"{"message":{"title":[" "]}}"#,
        ] {
            assert_eq!(
                parse_work(body),
                Err(invalid_response("Crossref work has no title"))
            );
        }

        let body = serde_json::to_vec(&json!({"message": {
            "title": ["é".repeat(MAX_TITLE_CHARS + 1)],
            "abstract": format!("<jats:p>{}</jats:p>", "é".repeat(MAX_ABSTRACT_CHARS + 1)),
            "author": vec![json!({"name": "é".repeat(MAX_AUTHOR_CHARS + 1)}); MAX_AUTHORS + 1],
            "reference": vec![json!({"DOI": "10.1234/example"}); MAX_REFERENCES + 1],
            "link": [{"URL": format!("https://example.invalid/{}", "a".repeat(MAX_PDF_URL_BYTES)), "content-type": "application/pdf"}]
        }}))?;
        let work = parse_work(&body)?;
        assert_eq!(work.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(
            work.abstract_text
                .as_deref()
                .map(|text| text.chars().count()),
            Some(MAX_ABSTRACT_CHARS)
        );
        assert_eq!(work.authors.len(), MAX_AUTHORS);
        assert!(
            work.authors
                .iter()
                .all(|author| author.chars().count() == MAX_AUTHOR_CHARS)
        );
        assert_eq!(work.referenced_works.len(), MAX_REFERENCES);
        assert_eq!(work.oa_pdf_url, None);
        Ok(())
    }
}
