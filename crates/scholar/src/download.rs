//! Open-access PDF downloads with a public HTTPS check before every hop.

use std::{path::Path, time::Duration};

use bytes::Bytes;
use futures::{StreamExt, future::BoxFuture, stream::BoxStream};
use reqwest::header::{CONTENT_TYPE, LOCATION};
use sha2::{Digest, Sha256};
use tempfile::{NamedTempFile, TempPath};
use thiserror::Error;
use tokio::io::{AsyncWriteExt, BufWriter};
use url::{Host, Url};

use crate::{checked_url, public_https_client};

const MAX_REDIRECTS: usize = 5;
/// The entire PDF signature must fit in this prefix, including any leading bytes.
pub const PDF_HEADER_BYTES: usize = 1024;
const MAGIC: &[u8] = b"%PDF-";

/// A temporary PDF ready for the file store. Dropping it removes the staged file.
pub struct DownloadedPdf {
    /// Path to move into the store while this value is alive.
    pub file: TempPath,
    /// Lowercase SHA-256 of all bytes, including any prefix.
    pub sha256_hex: String,
    /// Actual number of bytes written.
    pub size_bytes: u64,
    /// Last URL requested. May contain credentials in its query, so avoid logging it.
    pub final_url: String,
}

/// Safe to display without disclosing query parameters or response contents.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum DownloadError {
    /// Invalid or disallowed destination.
    #[error("The PDF link points to a disallowed address.")]
    Blocked,
    /// Redirect budget exhausted.
    #[error("The PDF link redirected more than five times.")]
    TooManyRedirects,
    /// Unsuccessful HTTP status.
    #[error("The PDF server returned HTTP {0}.")]
    HttpStatus(u16),
    /// Advertised or received size exceeds the configured limit.
    #[error("The PDF exceeds the limit of {max_bytes} bytes.")]
    TooLarge {
        /// Maximum permitted file size in bytes.
        max_bytes: u64,
    },
    /// Incompatible media type or missing PDF header.
    #[error("The downloaded file is not a PDF.")]
    NotPdf,
    /// Request or overall deadline expired.
    #[error("The PDF download timed out.")]
    Timeout,
    /// Client setup, connection or body read failed.
    #[error("Could not retrieve the PDF from the server.")]
    Network,
    /// Could not create or write the temporary file.
    #[error("Could not save the downloaded PDF.")]
    Io,
}

/// One HTTP exchange. Implementations must disable automatic redirects and
/// proxies and connect only to verified public addresses.
pub trait PdfTransport: Send + Sync {
    /// Fetches one validated URL, leaving its response body unread.
    fn get(&self, url: Url) -> BoxFuture<'_, Result<PdfResponse, DownloadError>>;
}

/// Headers and streaming body for one hop.
pub struct PdfResponse {
    /// HTTP status code.
    pub status: u16,
    /// Location header, possibly relative.
    pub location: Option<String>,
    /// Advertised byte count, if known.
    pub content_length: Option<u64>,
    /// Response bytes in order.
    pub body: BoxStream<'static, Result<Bytes, DownloadError>>,
}

// Keep the raw client private so callers cannot bypass URL validation.
struct HttpTransport(reqwest::Client);

fn network_error(error: reqwest::Error) -> DownloadError {
    if error.is_timeout() {
        DownloadError::Timeout
    } else {
        DownloadError::Network
    }
}

impl PdfTransport for HttpTransport {
    fn get(&self, url: Url) -> BoxFuture<'_, Result<PdfResponse, DownloadError>> {
        Box::pin(async move {
            let response = self.0.get(url).send().await.map_err(network_error)?;
            if response.status().is_success() {
                for value in response.headers().get_all(CONTENT_TYPE) {
                    check_media_type(value.as_bytes())?;
                }
            }
            Ok(PdfResponse {
                status: response.status().as_u16(),
                location: response
                    .headers()
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned),
                content_length: response.content_length(),
                body: response
                    .bytes_stream()
                    .map(|part| part.map_err(network_error))
                    .boxed(),
            })
        })
    }
}

/// Downloads PDFs within one time budget across all redirects and body reads.
pub struct PdfDownloader {
    transport: Box<dyn PdfTransport>,
    max_bytes: u64,
    timeout: Duration,
}

impl PdfDownloader {
    /// Builds the public-only client with a 120-second overall deadline and
    /// 30-second connection and idle read timeouts. Pass the same
    /// byte limit as the file store (default 50,000,000 bytes).
    ///
    /// # Errors
    /// Returns [`DownloadError::Network`] if the client cannot be built.
    pub fn new(max_bytes: u64) -> Result<Self, DownloadError> {
        let client = public_https_client()
            .connect_timeout(Duration::from_secs(30))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(|_| DownloadError::Network)?;
        Ok(Self::with_transport(HttpTransport(client), max_bytes))
    }

    /// Uses a trusted single-hop transport, such as an offline fixture.
    pub fn with_transport(transport: impl PdfTransport + 'static, max_bytes: u64) -> Self {
        Self {
            transport: Box::new(transport),
            max_bytes,
            timeout: Duration::from_secs(120),
        }
    }

    /// Sets the deadline for the complete operation.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Stages the PDF in a caller-controlled directory on the file store's volume.
    /// A failed or cancelled download drops the temporary path.
    ///
    /// # Errors
    /// Returns [`DownloadError`] for a disallowed destination, too many redirects,
    /// failed request, timeout, size violation, missing PDF header or file error.
    pub async fn download_pdf(
        &self,
        url: &str,
        temp_dir: &Path,
    ) -> Result<DownloadedPdf, DownloadError> {
        tokio::time::timeout(self.timeout, self.download(url, temp_dir))
            .await
            .map_err(|_| DownloadError::Timeout)?
    }

    async fn download(&self, input: &str, temp_dir: &Path) -> Result<DownloadedPdf, DownloadError> {
        let mut url = pdf_url(input)?;
        let mut redirects = 0;
        loop {
            let response = self.transport.get(url.clone()).await?;
            match (response.status, response.location.as_deref()) {
                (301 | 302 | 303 | 307 | 308, Some(location)) => {
                    if redirects == MAX_REDIRECTS {
                        return Err(DownloadError::TooManyRedirects);
                    }
                    let next = url.join(location).map_err(|_| DownloadError::Blocked)?;
                    url = pdf_url(next.as_str())?;
                    redirects += 1;
                }
                (200..=299, _) => return stage(response, url, temp_dir, self.max_bytes).await,
                (status, _) => return Err(DownloadError::HttpStatus(status)),
            }
        }
    }
}

fn pdf_url(input: &str) -> Result<Url, DownloadError> {
    let url = checked_url(input).map_err(|_| DownloadError::Blocked)?;
    // Url normalizes the default HTTPS port to None.
    if url.port().is_some() {
        return Err(DownloadError::Blocked);
    }
    if let Some(Host::Domain(name)) = url.host() {
        let name = name.trim_end_matches('.');
        if !name.contains('.') || name.ends_with(".localhost") || name.split('.').any(str::is_empty)
        {
            return Err(DownloadError::Blocked);
        }
    }
    Ok(url)
}

async fn stage(
    mut response: PdfResponse,
    url: Url,
    temp_dir: &Path,
    max_bytes: u64,
) -> Result<DownloadedPdf, DownloadError> {
    if response
        .content_length
        .is_some_and(|length| length > max_bytes)
    {
        return Err(DownloadError::TooLarge { max_bytes });
    }
    let dir = temp_dir.to_owned();
    let temp = tokio::task::spawn_blocking(move || NamedTempFile::new_in(dir))
        .await
        .map_err(|_| DownloadError::Io)?
        .map_err(|_| DownloadError::Io)?;
    let (handle, file) = temp.into_parts();
    let mut writer = BufWriter::new(tokio::fs::File::from_std(handle));
    let mut hash = Sha256::new();
    let mut size_bytes = 0_u64;
    // PDF readers tolerate a short prefix. Require the entire signature in
    // the first KiB, even across chunks and when the server declares PDF.
    let mut header = Vec::with_capacity(PDF_HEADER_BYTES);
    while let Some(part) = response.body.next().await {
        let bytes = part?;
        size_bytes = size_bytes
            .checked_add(bytes.len() as u64)
            .filter(|&size| size <= max_bytes)
            .ok_or(DownloadError::TooLarge { max_bytes })?;
        if header.len() < PDF_HEADER_BYTES {
            header.extend(bytes.iter().take(PDF_HEADER_BYTES - header.len()));
            if header.len() == PDF_HEADER_BYTES && !has_pdf_magic(&header) {
                return Err(DownloadError::NotPdf);
            }
        }
        hash.update(&bytes);
        writer
            .write_all(&bytes)
            .await
            .map_err(|_| DownloadError::Io)?;
    }
    if !has_pdf_magic(&header) {
        return Err(DownloadError::NotPdf);
    }
    writer.flush().await.map_err(|_| DownloadError::Io)?;
    let digest = Bytes::copy_from_slice(&hash.finalize());
    Ok(DownloadedPdf {
        file,
        sha256_hex: format!("{digest:x}"),
        size_bytes,
        final_url: url.into(),
    })
}

// Publishers use varied download types. Reject explicit text and structured
// responses here and require PDF magic for every remaining body in stage().
fn check_media_type(value: &[u8]) -> Result<(), DownloadError> {
    let kind = value
        .split(|&b| b == b';')
        .next()
        .unwrap_or_default()
        .trim_ascii()
        .to_ascii_lowercase();
    if kind.starts_with(b"text/")
        || kind == b"application/json"
        || kind == b"application/xml"
        || (kind.contains(&b'/') && (kind.ends_with(b"+xml") || kind.ends_with(b"+json")))
    {
        Err(DownloadError::NotPdf)
    } else {
        Ok(())
    }
}

/// Check for a complete PDF signature within the first KiB of an upload or download.
pub fn has_pdf_magic(header: &[u8]) -> bool {
    header
        .get(..PDF_HEADER_BYTES)
        .unwrap_or(header)
        .windows(MAGIC.len())
        .any(|window| window == MAGIC)
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::Mutex};

    use futures::stream;
    use tempfile::tempdir;

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;
    const START: &str = "https://papers.example/a/b?token=secret";

    #[test]
    fn signature_must_end_in_first_kib() {
        let mut bytes = vec![0; 1019];
        bytes.extend_from_slice(MAGIC);
        assert!(has_pdf_magic(&bytes));
        bytes.insert(0, 0);
        assert!(!has_pdf_magic(&bytes));
    }

    #[test]
    fn checks_declared_media_type() {
        for value in [
            "Application/PDF; charset=binary",
            "application/octet-stream",
            "application/x-pdf",
            "binary/octet-stream",
            "application/download",
            "application/force-download; filename=paper.pdf",
            "application/x-download",
            "application/pdfx",
        ] {
            assert_eq!(check_media_type(value.as_bytes()), Ok(()), "{value}");
        }
        for value in [
            "text/html; charset=utf-8",
            "TEXT/PLAIN",
            "application/xhtml+xml",
            "application/json",
            "application/xml",
            "image/svg+xml",
            " Application/Problem+JSON ; charset=utf-8",
        ] {
            assert_eq!(
                check_media_type(value.as_bytes()),
                Err(DownloadError::NotPdf),
                "{value}"
            );
        }
    }

    struct Script(Mutex<std::vec::IntoIter<(&'static str, PdfResponse)>>);

    impl PdfTransport for Script {
        fn get(&self, url: Url) -> BoxFuture<'_, Result<PdfResponse, DownloadError>> {
            Box::pin(async move {
                let (expected, response) = self
                    .0
                    .lock()
                    .map_err(|_| DownloadError::Network)?
                    .next()
                    .ok_or(DownloadError::Network)?;
                assert_eq!(url.as_str(), expected);
                Ok(response)
            })
        }
    }

    fn scripted(steps: Vec<(&'static str, PdfResponse)>, max: u64) -> PdfDownloader {
        PdfDownloader::with_transport(Script(Mutex::new(steps.into_iter())), max)
    }

    fn response(status: u16, location: Option<&str>) -> PdfResponse {
        PdfResponse {
            status,
            location: location.map(str::to_owned),
            content_length: None,
            body: stream::iter([
                Ok(Bytes::from_static(b"\n%P")),
                Ok(Bytes::from_static(b"DF-1.7")),
            ])
            .boxed(),
        }
    }

    #[test]
    fn builds_metadata_and_pdf_clients() -> TestResult {
        crate::ReqwestFetch::new()?;
        PdfDownloader::new(50_000_000)?;
        Ok(())
    }

    #[tokio::test]
    async fn blocks_unsafe_urls_initially_and_after_a_valid_hop() -> TestResult {
        let dir = tempdir()?;
        for url in [
            "https://[invalid/",
            "http://papers.example/",
            "https://user:pass@papers.example/",
            "https://user@papers.example/",
            "https://papers.example:8443/",
            "https://localhost/",
            "https://x.LOCALHOST./",
            "https://intranet/",
            "https://intranet./",
            "https://127.0.0.1/",
            "https://2130706433/",
            "https://10.0.0.1/",
            "https://172.16.1.1/",
            "https://192.168.0.1/",
            "https://169.254.169.254/latest/meta-data",
            "https://0.0.0.0/",
            "https://100.64.0.1/",
            "https://100.127.255.255/",
            "https://224.0.0.1/",
            "https://192.0.2.1/",
            "https://198.51.100.1/",
            "https://203.0.113.1/",
            "https://198.18.0.1/",
            "https://240.0.0.1/",
            "https://255.255.255.255/",
            "https://[::]/",
            "https://[::1]/",
            "https://[::ffff:10.0.0.1]/",
            "https://[::ffff:127.0.0.1]/",
            "https://[fe80::1]/",
            "https://[fc00::1]/",
            "https://[fd00::1]/",
            "https://[ff02::1]/",
            "https://[2001:db8::1]/",
            "https://[3fff::1]/",
            "https://[2002:7f00:1::]/",
        ] {
            let no_requests = scripted(vec![], 100);
            assert!(
                matches!(
                    no_requests.download_pdf(url, dir.path()).await,
                    Err(DownloadError::Blocked)
                ),
                "{url}"
            );
            let one_request = scripted(vec![(START, response(302, Some(url)))], 100);
            assert!(
                matches!(
                    one_request.download_pdf(START, dir.path()).await,
                    Err(DownloadError::Blocked)
                ),
                "{url}"
            );
        }
        Ok(())
    }

    #[test]
    fn permits_public_ip_literals_and_default_port() -> TestResult {
        pdf_url("https://8.8.8.8:443/")?;
        pdf_url("https://[2606:4700:4700::1111]/")?;
        Ok(())
    }

    #[tokio::test]
    async fn follows_five_redirects_and_stages_exact_limit_with_split_magic() -> TestResult {
        let dir = tempdir()?;
        let bytes = b"\n%PDF-1.7";
        let size = bytes.len() as u64;
        let last = "https://cdn.example/paper.pdf";
        let client = scripted(
            vec![
                (START, response(301, Some("../page"))),
                (
                    "https://papers.example/page",
                    response(302, Some("//cdn.example/x")),
                ),
                ("https://cdn.example/x", response(303, Some("/a/b"))),
                ("https://cdn.example/a/b", response(307, Some("next"))),
                (
                    "https://cdn.example/a/next",
                    response(308, Some("../paper.pdf")),
                ),
                (last, response(200, None)),
            ],
            size,
        );
        let pdf = client.download_pdf(START, dir.path()).await?;
        assert_eq!(pdf.final_url, last);
        assert_eq!(pdf.size_bytes, size);
        assert_eq!(pdf.file.parent(), Some(dir.path()));
        assert_eq!(fs::read(&pdf.file)?, bytes);
        let expected: String = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(pdf.sha256_hex, expected);
        drop(pdf);
        assert!(dir.path().read_dir()?.next().is_none());
        Ok(())
    }

    #[tokio::test]
    async fn refuses_sixth_redirect() -> TestResult {
        let dir = tempdir()?;
        let steps = (0..6)
            .map(|_| (START, response(302, Some(START))))
            .collect();
        assert!(matches!(
            scripted(steps, 100).download_pdf(START, dir.path()).await,
            Err(DownloadError::TooManyRedirects)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_status_without_disclosing_query_or_body() -> TestResult {
        let dir = tempdir()?;
        for status in [302, 304, 404, 500] {
            let client = scripted(vec![(START, response(status, None))], 100);
            let error = client
                .download_pdf(START, dir.path())
                .await
                .err()
                .ok_or("expected failure")?;
            assert_eq!(error, DownloadError::HttpStatus(status));
            assert!(!error.to_string().contains("secret"));
            assert!(!error.to_string().contains("PDF-1.7"));
        }
        Ok(())
    }

    #[tokio::test]
    async fn rejects_declared_size_before_polling_body() -> TestResult {
        let dir = tempdir()?;
        let mut reply = response(200, None);
        reply.content_length = Some(11);
        reply.body = stream::iter([Err(DownloadError::Network)]).boxed();
        let client = scripted(vec![(START, reply)], 10);
        assert!(matches!(
            client.download_pdf(START, dir.path()).await,
            Err(DownloadError::TooLarge { max_bytes: 10 })
        ));
        assert!(dir.path().read_dir()?.next().is_none());
        Ok(())
    }

    #[tokio::test]
    async fn enforces_stream_limit_despite_understated_length_and_cleans_up() -> TestResult {
        let dir = tempdir()?;
        let mut reply = response(200, None);
        reply.content_length = Some(3);
        let client = scripted(vec![(START, reply)], 8);
        assert!(matches!(
            client.download_pdf(START, dir.path()).await,
            Err(DownloadError::TooLarge { max_bytes: 8 })
        ));
        assert!(dir.path().read_dir()?.next().is_none());
        Ok(())
    }

    #[tokio::test]
    async fn rejects_missing_or_late_magic_and_cleans_up() -> TestResult {
        let dir = tempdir()?;
        for body in [
            vec![],
            b"<html>".to_vec(),
            [vec![0; 1020], MAGIC.to_vec()].concat(),
        ] {
            let mut reply = response(200, None);
            reply.body = stream::iter([Ok(Bytes::from(body))]).boxed();
            let client = scripted(vec![(START, reply)], 2048);
            assert!(matches!(
                client.download_pdf(START, dir.path()).await,
                Err(DownloadError::NotPdf)
            ));
            assert!(dir.path().read_dir()?.next().is_none());
        }
        Ok(())
    }

    #[tokio::test]
    async fn cleans_up_on_interrupted_stream_and_reports_missing_directory() -> TestResult {
        let dir = tempdir()?;
        let mut reply = response(200, None);
        reply.body = reply
            .body
            .chain(stream::iter([Err(DownloadError::Network)]))
            .boxed();
        let client = scripted(vec![(START, reply), (START, response(200, None))], 100);
        assert!(matches!(
            client.download_pdf(START, dir.path()).await,
            Err(DownloadError::Network)
        ));
        assert!(dir.path().read_dir()?.next().is_none());
        assert!(matches!(
            client
                .download_pdf(START, &dir.path().join("missing"))
                .await,
            Err(DownloadError::Io)
        ));
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn times_out_on_stalled_body() -> TestResult {
        let dir = tempdir()?;
        let mut reply = response(200, None);
        reply.body = stream::pending().boxed();
        let client = scripted(vec![(START, reply)], 100).with_timeout(Duration::from_secs(2));
        assert!(matches!(
            client.download_pdf(START, dir.path()).await,
            Err(DownloadError::Timeout)
        ));
        assert!(dir.path().read_dir()?.next().is_none());
        Ok(())
    }
}
