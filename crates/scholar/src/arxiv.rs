//! arXiv metadata lookups through the Atom API.

use std::{sync::Arc, time::Duration};

use domain::values::{ArxivId, Doi, Identifier, PublicationYear};
use futures::future::BoxFuture;
use quick_xml::{
    NsReader, XmlVersion,
    escape::resolve_xml_entity,
    events::{BytesStart, Event},
    name::{Namespace, ResolveResult},
};
use reqwest::Url;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::{
    sync::Mutex,
    task::spawn_blocking,
    time::{Instant, sleep, sleep_until},
};

use crate::{
    CacheBackend, Fetch, MAX_RESPONSE_BYTES, ScholarError, ScholarlySource, SourceKind,
    WorkMetadata, checked_url,
};

const REQUEST_INTERVAL: Duration = Duration::from_secs(3);
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const QUERY_URL: &str = "https://export.arxiv.org/api/query?id_list=";
const ATOM_XML: &str = "application/atom+xml";
const ATOM_NAMESPACE: &str = "http://www.w3.org/2005/Atom";
const ARXIV_NAMESPACE: &str = "http://arxiv.org/schemas/atom";
const MAX_TITLE_CHARS: usize = 1_000;
const MAX_ABSTRACT_CHARS: usize = 20_000;
const MAX_AUTHOR_CHARS: usize = 500;
const MAX_AUTHORS: usize = 500;
const MAX_PDF_URL_BYTES: usize = 4_096;

/// Looks up arXiv IDs, sharing a three-second request interval across all calls on this client.
pub struct ArxivClient {
    fetch: Arc<dyn Fetch>,
    cache: Arc<dyn CacheBackend>,
    next_request: Mutex<Option<Instant>>,
}

impl ArxivClient {
    /// Creates an arXiv client with the supplied transport and response cache.
    #[must_use]
    pub fn new(fetch: Arc<dyn Fetch>, cache: Arc<dyn CacheBackend>) -> Self {
        Self {
            fetch,
            cache,
            next_request: Mutex::new(None),
        }
    }

    async fn lookup_arxiv(&self, id: &ArxivId) -> Result<WorkMetadata, ScholarError> {
        let key = id.as_str();
        let (body, from_cache) = match self.cache.get(SourceKind::Arxiv, key).await? {
            Some(body) => (body, true),
            None => (self.fetch_body(key).await?, false),
        };
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(ScholarError::TooLarge);
        }
        let (body, work) = spawn_blocking(move || parse_feed(&body).map(|work| (body, work)))
            .await
            .map_err(|_| ScholarError::Unavailable {
                reason: "could not process the arXiv response".to_owned(),
            })??;
        if !from_cache {
            self.cache.put(SourceKind::Arxiv, key, body).await?;
        }
        Ok(work)
    }

    async fn fetch_body(&self, key: &str) -> Result<Vec<u8>, ScholarError> {
        // Validated arXiv IDs contain only letters, digits, dots, hyphens and slashes.
        let url = format!("{QUERY_URL}{key}");
        self.wait_for_request().await;
        let mut response = self.fetch.get(&url, ATOM_XML).await?;
        if response.status == 429 {
            let backoff = response
                .retry_after
                .unwrap_or(REQUEST_INTERVAL)
                .min(MAX_BACKOFF);
            sleep(backoff).await;
            self.wait_for_request().await;
            response = self.fetch.get(&url, ATOM_XML).await?;
        }

        match response.status {
            200..=299 => Ok(response.body),
            404 => Err(ScholarError::NotFound),
            429 => Err(ScholarError::RateLimited {
                retry_after: response.retry_after,
            }),
            300..=399 => Err(ScholarError::Unavailable {
                reason: "arXiv returned an unexpected redirect".to_owned(),
            }),
            _ => Err(ScholarError::Unavailable {
                reason: "arXiv returned an unsuccessful status".to_owned(),
            }),
        }
    }

    async fn wait_for_request(&self) {
        loop {
            let deadline = {
                let mut next_request = self.next_request.lock().await;
                let now = Instant::now();
                match *next_request {
                    Some(deadline) if now < deadline => deadline,
                    _ => {
                        *next_request = Some(now + REQUEST_INTERVAL);
                        return;
                    }
                }
            };
            sleep_until(deadline).await;
        }
    }
}

impl ScholarlySource for ArxivClient {
    fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>> {
        let id = match id {
            Identifier::Arxiv(id) => Some(id.clone()),
            Identifier::Doi(_) => None,
        };
        Box::pin(async move {
            let id = id.ok_or(ScholarError::NotFound)?;
            self.lookup_arxiv(&id).await
        })
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Arxiv
    }
}

type AtomReader<'a> = NsReader<&'a [u8]>;

fn parse_feed(body: &[u8]) -> Result<WorkMetadata, ScholarError> {
    let xml = std::str::from_utf8(body).map_err(|_| malformed_xml())?;
    let mut reader = NsReader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    reader.config_mut().check_comments = true;
    let mut in_feed = false;
    let mut closed_feed = false;
    let mut first_entry = None;

    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(|_| malformed_xml())?;
        match event {
            Event::Start(tag) if in_feed => {
                if first_entry.is_none()
                    && is_atom(namespace)
                    && tag.local_name().as_ref() == "entry"
                {
                    first_entry = Some(read_entry(&mut reader)?);
                } else {
                    reader
                        .read_to_end(tag.name())
                        .map_err(|_| malformed_xml())?;
                }
            }
            Event::Start(tag)
                if !closed_feed && is_atom(namespace) && tag.local_name().as_ref() == "feed" =>
            {
                in_feed = true;
            }
            Event::End(_) if in_feed => {
                in_feed = false;
                closed_feed = true;
            }
            Event::Decl(_) if !in_feed && !closed_feed => {}
            Event::Comment(_) | Event::PI(_) => {}
            Event::Text(text) if text.trim().is_empty() => {}
            Event::Eof if closed_feed => break,
            _ => return Err(malformed_xml()),
        }
    }

    let (work, error_id) = first_entry.ok_or(ScholarError::NotFound)?;
    if error_id || work.title == "Error" {
        return Err(ScholarError::NotFound);
    }
    if work.title.is_empty() {
        return Err(ScholarError::InvalidResponse {
            reason: "arXiv entry is missing a title".to_owned(),
        });
    }
    Ok(work)
}

fn read_entry(reader: &mut AtomReader<'_>) -> Result<(WorkMetadata, bool), ScholarError> {
    let mut work = WorkMetadata {
        title: String::new(),
        authors: Vec::new(),
        year: None,
        abstract_text: None,
        doi: None,
        arxiv_id: None,
        openalex_id: None,
        venue: None,
        referenced_works: Vec::new(),
        oa_pdf_url: None,
        source: SourceKind::Arxiv,
    };
    let mut error_id = false;
    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(|_| malformed_xml())?;
        let tag = match event {
            Event::Start(tag) => tag,
            Event::End(_) => break,
            Event::Comment(_) | Event::PI(_) => continue,
            Event::Text(text) if text.trim().is_empty() => continue,
            _ => return Err(malformed_xml()),
        };
        let local_name = tag.local_name();
        if matches!(namespace, ResolveResult::Bound(Namespace(ARXIV_NAMESPACE)))
            && local_name.as_ref() == "doi"
        {
            work.doi = Doi::parse(&read_text(reader)?).ok();
            continue;
        }
        match (is_atom(namespace), local_name.as_ref()) {
            (true, "title") => {
                work.title = collapse_whitespace(&read_text(reader)?, MAX_TITLE_CHARS)
            }
            (true, "id") => {
                let id = read_text(reader)?;
                error_id |= id.contains("api/errors");
                work.arxiv_id = ArxivId::parse(&id).ok();
            }
            (true, "published") => {
                let published = read_text(reader)?;
                work.year = OffsetDateTime::parse(published.trim(), &Rfc3339)
                    .ok()
                    .and_then(|date| {
                        PublicationYear::new(date.year(), OffsetDateTime::now_utc().year()).ok()
                    })
                    .map(PublicationYear::get);
            }
            (true, "summary") => {
                let summary = read_text(reader)?;
                let summary = summary.trim();
                work.abstract_text = (!summary.is_empty())
                    .then(|| summary.chars().take(MAX_ABSTRACT_CHARS).collect());
            }
            (true, "author") if work.authors.len() < MAX_AUTHORS => {
                if let Some(name) = read_author(reader)? {
                    work.authors.push(name);
                }
            }
            (true, "link") if work.oa_pdf_url.is_none() => {
                work.oa_pdf_url = pdf_link(&tag)?;
                reader
                    .read_to_end(tag.name())
                    .map_err(|_| malformed_xml())?;
            }
            _ => {
                reader
                    .read_to_end(tag.name())
                    .map_err(|_| malformed_xml())?;
            }
        }
    }

    Ok((work, error_id))
}

fn is_atom(namespace: ResolveResult<'_>) -> bool {
    matches!(
        namespace,
        ResolveResult::Unbound | ResolveResult::Bound(Namespace(ATOM_NAMESPACE))
    )
}

fn read_author(reader: &mut AtomReader<'_>) -> Result<Option<String>, ScholarError> {
    let mut name = None;
    loop {
        let (namespace, event) = reader.read_resolved_event().map_err(|_| malformed_xml())?;
        match event {
            Event::Start(tag) if is_atom(namespace) && tag.local_name().as_ref() == "name" => {
                let text = collapse_whitespace(&read_text(reader)?, MAX_AUTHOR_CHARS);
                name = (!text.is_empty()).then_some(text);
            }
            Event::Start(tag) => {
                reader
                    .read_to_end(tag.name())
                    .map_err(|_| malformed_xml())?;
            }
            Event::End(_) => return Ok(name),
            Event::Eof | Event::DocType(_) | Event::Decl(_) => return Err(malformed_xml()),
            _ => {}
        }
    }
}

fn read_text(reader: &mut AtomReader<'_>) -> Result<String, ScholarError> {
    let mut text = String::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event().map_err(|_| malformed_xml())? {
            Event::Text(value) => text.push_str(&value.xml10_content()),
            Event::CData(value) => text.push_str(&value.xml10_content()),
            Event::GeneralRef(value) => {
                match value.resolve_char_ref().map_err(|_| malformed_xml())? {
                    Some(character) => text.push(character),
                    None => text.push_str(resolve_xml_entity(&value).ok_or_else(malformed_xml)?),
                }
            }
            Event::Start(_) => depth += 1,
            Event::End(_) if depth == 0 => return Ok(text),
            Event::End(_) => depth -= 1,
            Event::Comment(_) | Event::PI(_) => {}
            _ => return Err(malformed_xml()),
        }
    }
}

fn collapse_whitespace(text: &str, limit: usize) -> String {
    let mut collapsed: String = text
        .split_whitespace()
        .flat_map(|word| word.chars().chain(std::iter::once(' ')))
        .take(limit)
        .collect();
    if collapsed.ends_with(' ') {
        collapsed.pop();
    }
    collapsed
}

fn pdf_link(tag: &BytesStart<'_>) -> Result<Option<String>, ScholarError> {
    let mut href = None;
    let mut is_pdf = false;
    for attr in tag.attributes() {
        let attr = attr.map_err(|_| malformed_xml())?;
        match attr.key.as_ref() {
            "href" => {
                href = Some(
                    attr.normalized_value(XmlVersion::Implicit1_0)
                        .map_err(|_| malformed_xml())?,
                )
            }
            "title" => {
                is_pdf |= attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|_| malformed_xml())?
                    == "pdf"
            }
            "type" => {
                is_pdf |= attr
                    .normalized_value(XmlVersion::Implicit1_0)
                    .map_err(|_| malformed_xml())?
                    == "application/pdf"
            }
            _ => {}
        }
    }
    Ok(href.filter(|_| is_pdf).as_deref().and_then(https_pdf_url))
}

fn https_pdf_url(href: &str) -> Option<String> {
    if href.len() > MAX_PDF_URL_BYTES {
        return None;
    }
    let mut url = Url::parse(href).ok()?;
    match url.scheme() {
        "http" => url.set_scheme("https").ok()?,
        "https" => {}
        _ => return None,
    }
    if url.as_str().len() > MAX_PDF_URL_BYTES {
        return None;
    }
    checked_url(url.as_str()).ok().map(Into::into)
}

fn malformed_xml() -> ScholarError {
    ScholarError::InvalidResponse {
        reason: "malformed arXiv Atom response".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, error::Error};

    use domain::values::parse_identifier;

    use super::*;
    use crate::{
        FetchResponse, MemoryCache,
        fixture::{FixtureFetch, FixtureScholarlySource},
    };

    const VALID_FEED: &[u8] = b"<feed><entry><title>Example Paper</title></entry></feed>";

    #[derive(Default)]
    struct ScriptedFetch {
        script: Mutex<VecDeque<FetchResponse>>,
        requests: Mutex<Vec<(String, Instant)>>,
    }

    impl ScriptedFetch {
        fn new(responses: impl IntoIterator<Item = FetchResponse>) -> Arc<Self> {
            Arc::new(Self {
                script: Mutex::new(responses.into_iter().collect()),
                requests: Mutex::default(),
            })
        }
    }

    impl Fetch for ScriptedFetch {
        fn get(
            &self,
            url: &str,
            accept: &str,
        ) -> BoxFuture<'_, Result<FetchResponse, ScholarError>> {
            assert_eq!(accept, "application/atom+xml");
            let request = (url.to_owned(), Instant::now());
            Box::pin(async move {
                self.requests.lock().await.push(request);
                self.script
                    .lock()
                    .await
                    .pop_front()
                    .ok_or_else(|| ScholarError::Unavailable {
                        reason: "unexpected request in scripted arXiv test".to_owned(),
                    })
            })
        }
    }

    fn response(status: u16, retry_after: Option<Duration>) -> FetchResponse {
        FetchResponse {
            status,
            body: VALID_FEED.to_vec(),
            retry_after,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn recorded_feeds_match_fixture_metadata() -> Result<(), Box<dyn Error>> {
        let client = ArxivClient::new(Arc::new(FixtureFetch), Arc::new(MemoryCache::default()));
        for input in ["1706.03762", "1810.04805"] {
            let id = parse_identifier(input)?;
            let work = client.lookup(&id).await?;
            let expected = FixtureScholarlySource.lookup(&id).await?;
            assert_eq!(work.title, expected.title);
            assert_eq!(work.authors, expected.authors);
            assert_eq!(work.year, expected.year);
            assert_eq!(work.arxiv_id, expected.arxiv_id);
            assert_eq!(work.doi, expected.doi);
            assert_eq!(work.oa_pdf_url, expected.oa_pdf_url);
            assert_eq!(work.source, SourceKind::Arxiv);
            assert!(work.referenced_works.is_empty());
            assert!(
                work.abstract_text
                    .is_some_and(|summary| !summary.is_empty())
            );
        }
        assert_eq!(client.kind(), SourceKind::Arxiv);
        Ok(())
    }

    #[tokio::test]
    async fn empty_recorded_feed_is_not_found() -> Result<(), ScholarError> {
        // The fixture ID has an invalid month, so read the recording through the transport.
        let response = FixtureFetch
            .get(
                "https://export.arxiv.org/api/query?id_list=9999.99999",
                ATOM_XML,
            )
            .await?;
        assert_eq!(response.status, 200);
        assert_eq!(parse_feed(&response.body), Err(ScholarError::NotFound));
        Ok(())
    }

    #[test]
    fn error_entries_are_not_found() {
        for xml in [
            "<feed><entry><title>Error</title></entry></feed>",
            "<feed><entry><id>http://arxiv.org/api/errors#bad</id></entry></feed>",
        ] {
            assert_eq!(parse_feed(xml.as_bytes()), Err(ScholarError::NotFound));
        }
    }

    #[test]
    fn malformed_xml_and_missing_titles_are_invalid_responses() {
        for xml in [
            b"<feed><entry><title>Example</entry></feed>".as_slice(),
            b"<feed><entry><title>Error</title></entry>",
            b"<feed><entry><title>Example</title></entry></feed>trailing text",
            b"<feed><entry><title>\xff</title></entry></feed>",
            b"<feed><entry><title>   </title></entry></feed>",
            br#"<!DOCTYPE feed [<!ENTITY example SYSTEM "file:///example">]>
                <feed><entry><title>&example;</title></entry></feed>"#,
        ] {
            assert!(
                matches!(parse_feed(xml), Err(ScholarError::InvalidResponse { .. })),
                "{}",
                String::from_utf8_lossy(xml)
            );
        }
    }

    #[test]
    fn normalizes_fields_and_uses_only_the_first_entry() -> Result<(), ScholarError> {
        let xml = br#"<atom:feed xmlns:atom="http://www.w3.org/2005/Atom"
                xmlns:x="http://arxiv.org/schemas/atom">
            <atom:entry>
                <atom:title> Papers  &amp;
                    Notes &#x2605;</atom:title>
                <atom:author><atom:name> Ada   Lovelace </atom:name></atom:author>
                <atom:author><atom:name/></atom:author>
                <atom:summary><![CDATA[Use <examples> & notes.]]></atom:summary>
                <atom:id>https://arxiv.org/abs/math.GT/0309136v2</atom:id>
                <x:doi>https://doi.org/10.1234/EXAMPLE</x:doi>
                <atom:link type="application/pdf" href="http://arxiv.org/pdf/math.GT/0309136v2"/>
            </atom:entry>
            <atom:entry><atom:title>Error</atom:title></atom:entry>
        </atom:feed>"#;
        let work = parse_feed(xml)?;
        assert_eq!(work.title, "Papers & Notes ★");
        assert_eq!(work.authors, ["Ada Lovelace"]);
        assert_eq!(
            work.abstract_text.as_deref(),
            Some("Use <examples> & notes.")
        );
        assert_eq!(
            work.arxiv_id.as_ref().map(ArxivId::as_str),
            Some("math.GT/0309136")
        );
        assert_eq!(work.doi.as_ref().map(Doi::as_str), Some("10.1234/example"));
        assert_eq!(
            work.oa_pdf_url.as_deref(),
            Some("https://arxiv.org/pdf/math.GT/0309136v2")
        );
        assert_eq!(work.year, None);
        Ok(())
    }

    #[test]
    fn caps_text_fields_and_drops_invalid_optional_values() -> Result<(), ScholarError> {
        let authors = format!(
            "<author><name>{}</name></author>",
            "é".repeat(MAX_AUTHOR_CHARS + 1)
        );
        let xml = format!(
            r#"<feed xmlns:a="http://arxiv.org/schemas/atom"><entry>
                <title>{}</title><summary>{}</summary>{}
                <id>invalid</id><a:doi>invalid</a:doi><published>9999-01-01T00:00:00Z</published>
                <link title="pdf" href="http://127.0.0.1/invalid"/>
            </entry></feed>"#,
            "é".repeat(MAX_TITLE_CHARS + 1),
            "é".repeat(MAX_ABSTRACT_CHARS + 1),
            authors.repeat(MAX_AUTHORS + 1),
        );
        let work = parse_feed(xml.as_bytes())?;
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
                .all(|name| name.chars().count() == MAX_AUTHOR_CHARS)
        );
        assert_eq!(work.arxiv_id, None);
        assert_eq!(work.doi, None);
        assert_eq!(work.year, None);
        assert_eq!(work.oa_pdf_url, None);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn canonical_cache_hit_avoids_fetch_and_dois_are_unsupported()
    -> Result<(), Box<dyn Error>> {
        let fetch = ScriptedFetch::new([response(200, None)]);
        let cache = Arc::new(MemoryCache::default());
        let client = ArxivClient::new(fetch.clone(), cache.clone());
        let doi = parse_identifier("10.1234/example")?;
        assert_eq!(client.lookup(&doi).await, Err(ScholarError::NotFound));

        let versioned = parse_identifier("https://arxiv.org/abs/1706.03762v7")?;
        let plain = parse_identifier("1706.03762")?;
        let work = client.lookup(&versioned).await?;
        assert_eq!(client.lookup(&plain).await?, work);
        assert_eq!(
            cache.get(SourceKind::Arxiv, "1706.03762").await?.as_deref(),
            Some(VALID_FEED)
        );
        let requests = fetch.requests.lock().await;
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests.first().map(|(url, _)| url.as_str()),
            Some("https://export.arxiv.org/api/query?id_list=1706.03762")
        );
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn retries_a_429_once_with_capped_backoff() -> Result<(), Box<dyn Error>> {
        let fetch = ScriptedFetch::new([
            response(429, Some(Duration::from_secs(60))),
            response(200, None),
        ]);
        let client = ArxivClient::new(fetch.clone(), Arc::new(MemoryCache::default()));
        let id = parse_identifier("1706.03762")?;
        assert_eq!(client.lookup(&id).await?.title, "Example Paper");
        let requests = fetch.requests.lock().await;
        assert_eq!(requests.len(), 2);
        let elapsed = requests
            .last()
            .zip(requests.first())
            .map(|(last, first)| last.1 - first.1);
        assert!(elapsed.is_some_and(|elapsed| {
            (Duration::from_secs(30)..Duration::from_secs(31)).contains(&elapsed)
        }));
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn unsuccessful_http_responses_are_not_cached() -> Result<(), Box<dyn Error>> {
        let retry_after = Some(Duration::from_secs(5));
        let fetch = ScriptedFetch::new([
            response(404, None),
            response(302, None),
            response(503, None),
            response(429, None),
            response(429, retry_after),
        ]);
        let cache = Arc::new(MemoryCache::default());
        let client = ArxivClient::new(fetch.clone(), cache.clone());
        let id = parse_identifier("1706.03762")?;
        for expected in [
            ScholarError::NotFound,
            ScholarError::Unavailable {
                reason: "arXiv returned an unexpected redirect".to_owned(),
            },
            ScholarError::Unavailable {
                reason: "arXiv returned an unsuccessful status".to_owned(),
            },
            ScholarError::RateLimited { retry_after },
        ] {
            assert_eq!(client.lookup(&id).await, Err(expected));
            assert_eq!(cache.get(SourceKind::Arxiv, "1706.03762").await?, None);
        }
        assert_eq!(fetch.requests.lock().await.len(), 5);
        Ok(())
    }

    #[tokio::test]
    async fn rejects_oversized_response_bodies() -> Result<(), Box<dyn Error>> {
        let fetch = ScriptedFetch::new([FetchResponse {
            status: 200,
            body: vec![b' '; MAX_RESPONSE_BYTES + 1],
            retry_after: None,
        }]);
        let cache = Arc::new(MemoryCache::default());
        let client = ArxivClient::new(fetch, cache.clone());
        let id = parse_identifier("1706.03762")?;
        assert_eq!(client.lookup(&id).await, Err(ScholarError::TooLarge));
        assert_eq!(cache.get(SourceKind::Arxiv, "1706.03762").await?, None);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_requests_start_at_least_three_seconds_apart() -> Result<(), Box<dyn Error>>
    {
        let fetch = ScriptedFetch::new([200, 200, 200].map(|status| response(status, None)));
        let client = ArxivClient::new(fetch.clone(), Arc::new(MemoryCache::default()));
        let first = parse_identifier("1706.03762")?;
        let second = parse_identifier("1810.04805")?;
        let third = parse_identifier("2401.01234")?;
        let (first, second, third) = tokio::join!(
            client.lookup(&first),
            client.lookup(&second),
            client.lookup(&third),
        );
        for work in [first, second, third] {
            assert_eq!(work?.title, "Example Paper");
        }
        let requests = fetch.requests.lock().await;
        assert_eq!(requests.len(), 3);
        for ((_, earlier), (_, later)) in requests.iter().zip(requests.iter().skip(1)) {
            assert!(
                (Duration::from_secs(3)..Duration::from_secs(4)).contains(&(*later - *earlier))
            );
        }
        Ok(())
    }
}
