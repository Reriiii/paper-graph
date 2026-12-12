//! Offline scholarly metadata and recorded HTTP responses for tests.

use std::path::{Path, PathBuf};

use domain::values::{ArxivId, Identifier};
use futures::future::{BoxFuture, ready};
use reqwest::Url;

use crate::{
    Fetch, FetchResponse, ReferencedWork, ScholarError, ScholarlySource, SourceKind, WorkMetadata,
};

const ATTENTION_ID: &str = "1706.03762";
const BERT_ARXIV_ID: &str = "1810.04805";
const BERT_DOI: &str = "10.18653/v1/n19-1423";
const MISSING_DOI: &str = "10.9999/paper-graph-does-not-exist";
const BERT_TITLE: &str =
    "BERT: Pre-training of Deep Bidirectional Transformers for Language Understanding";
const BERT_AUTHORS: [&str; 4] = [
    "Jacob Devlin",
    "Ming-Wei Chang",
    "Kenton Lee",
    "Kristina Toutanova",
];

/// Returns the workspace directory containing the recorded scholarly responses.
#[must_use]
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/scholar")
}

/// Serves the recorded responses listed in `fixtures/scholar/README.md`.
///
/// Matching uses the HTTPS host and path, plus `id_list` for arXiv. Other
/// query parameters, including `api_key` and `mailto`, are ignored. DOI paths
/// match case-insensitively and accept encoded DOI separators.
#[derive(Debug, Default)]
pub struct FixtureFetch;

impl Fetch for FixtureFetch {
    fn get(&self, url: &str, _: &str) -> BoxFuture<'_, Result<FetchResponse, ScholarError>> {
        let recording = Url::parse(url).ok().as_ref().and_then(recorded_response);
        Box::pin(async move {
            let Some((file, status)) = recording else {
                return Ok(FetchResponse {
                    status: 404,
                    body: Vec::new(),
                    retry_after: None,
                });
            };
            let body = tokio::fs::read(fixtures_dir().join(file))
                .await
                .map_err(|_| ScholarError::Unavailable {
                    reason: format!("could not read scholarly fixture {file}"),
                })?;
            Ok(FetchResponse {
                status,
                body,
                retry_after: None,
            })
        })
    }
}

fn recorded_response(url: &Url) -> Option<(&'static str, u16)> {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }

    match url.host_str()? {
        "export.arxiv.org" if url.path() == "/api/query" => {
            let mut ids = url.query_pairs().filter(|(key, _)| key == "id_list");
            let (_, id) = ids.next()?;
            if ids.next().is_some() {
                return None;
            }
            match id.as_ref() {
                ATTENTION_ID => Some(("arxiv-1706.03762.atom.xml", 200)),
                BERT_ARXIV_ID => Some(("arxiv-1810.04805.atom.xml", 200)),
                "9999.99999" => Some(("arxiv-not-found.atom.xml", 200)),
                _ => None,
            }
        }
        "api.openalex.org" => {
            let doi = doi_path(url.path().strip_prefix("/works/")?);
            match doi.strip_prefix("doi:")? {
                BERT_DOI => Some(("openalex-work-N19-1423.json", 200)),
                "10.48550/arxiv.1706.03762" => Some(("openalex-work-arxiv-1706.03762.json", 200)),
                MISSING_DOI => Some(("openalex-not-found.json", 404)),
                _ => None,
            }
        }
        "api.crossref.org" => match doi_path(url.path().strip_prefix("/works/")?).as_str() {
            BERT_DOI => Some(("crossref-work-N19-1423.json", 200)),
            MISSING_DOI => Some(("crossref-not-found.json", 404)),
            _ => None,
        },
        _ => None,
    }
}

fn doi_path(path: &str) -> String {
    path.to_ascii_lowercase()
        .replace("%2f", "/")
        .replace("%3a", ":")
}

/// Supplies handwritten metadata for the recorded arXiv and ACL identifiers.
///
/// The arXiv works have versioned PDF links. The ACL BERT DOI models the
/// metadata-only Crossref fallback, with a sample of OpenAlex references.
#[derive(Debug, Default)]
pub struct FixtureScholarlySource;

impl ScholarlySource for FixtureScholarlySource {
    fn lookup(&self, id: &Identifier) -> BoxFuture<'_, Result<WorkMetadata, ScholarError>> {
        let work = match id {
            Identifier::Arxiv(id) => arxiv_metadata(id),
            Identifier::Doi(doi) if doi.as_str() == BERT_DOI => Ok(WorkMetadata {
                title: BERT_TITLE.to_owned(),
                authors: BERT_AUTHORS.map(str::to_owned).into(),
                year: Some(2019),
                abstract_text: None,
                doi: Some(doi.clone()),
                arxiv_id: None,
                openalex_id: None,
                venue: Some(
                    concat!(
                        "Proceedings of the 2019 Conference of the North American Chapter of the ",
                        "Association for Computational Linguistics: Human Language Technologies, ",
                        "Volume 1 (Long and Short Papers)"
                    )
                    .to_owned(),
                ),
                referenced_works: ["W131533222", "W1539309091", "W1566289585"]
                    .into_iter()
                    .map(|id| ReferencedWork {
                        doi: None,
                        openalex_id: Some(id.to_owned()),
                        title: None,
                    })
                    .collect(),
                oa_pdf_url: None,
                source: SourceKind::Crossref,
            }),
            Identifier::Doi(_) => Err(ScholarError::NotFound),
        };
        Box::pin(ready(work))
    }

    /// Returns the fixture's primary provider. Each work carries its own provider.
    fn kind(&self) -> SourceKind {
        SourceKind::Arxiv
    }
}

fn arxiv_metadata(id: &ArxivId) -> Result<WorkMetadata, ScholarError> {
    let (title, authors, year, pdf): (&str, &[_], _, _) = match id.as_str() {
        ATTENTION_ID => (
            "Attention Is All You Need",
            &[
                "Ashish Vaswani",
                "Noam Shazeer",
                "Niki Parmar",
                "Jakob Uszkoreit",
                "Llion Jones",
                "Aidan N. Gomez",
                "Lukasz Kaiser",
                "Illia Polosukhin",
            ],
            2017,
            "https://arxiv.org/pdf/1706.03762v7",
        ),
        BERT_ARXIV_ID => (
            BERT_TITLE,
            &BERT_AUTHORS,
            2018,
            "https://arxiv.org/pdf/1810.04805v2",
        ),
        _ => return Err(ScholarError::NotFound),
    };
    Ok(WorkMetadata {
        title: title.to_owned(),
        authors: authors.iter().map(|name| (*name).to_owned()).collect(),
        year: Some(year),
        abstract_text: None,
        doi: None,
        arxiv_id: Some(id.clone()),
        openalex_id: None,
        venue: None,
        referenced_works: Vec::new(),
        oa_pdf_url: Some(pdf.to_owned()),
        source: SourceKind::Arxiv,
    })
}

#[cfg(test)]
mod tests {
    use domain::values::parse_identifier;

    use super::*;

    #[tokio::test]
    async fn fetch_serves_each_recorded_response() -> Result<(), Box<dyn std::error::Error>> {
        for (url, file, status) in [
            (
                "https://export.arxiv.org/api/query?id_list=1706.03762",
                "arxiv-1706.03762.atom.xml",
                200,
            ),
            (
                "https://export.arxiv.org/api/query?id_list=1810.04805",
                "arxiv-1810.04805.atom.xml",
                200,
            ),
            (
                "https://export.arxiv.org/api/query?id_list=9999.99999",
                "arxiv-not-found.atom.xml",
                200,
            ),
            (
                "https://api.openalex.org/works/doi:10.18653/v1/N19-1423",
                "openalex-work-N19-1423.json",
                200,
            ),
            (
                "https://api.openalex.org/works/doi:10.48550/arxiv.1706.03762",
                "openalex-work-arxiv-1706.03762.json",
                200,
            ),
            (
                "https://api.openalex.org/works/doi:10.9999/paper-graph-does-not-exist",
                "openalex-not-found.json",
                404,
            ),
            (
                "https://api.crossref.org/works/10.18653/v1/N19-1423",
                "crossref-work-N19-1423.json",
                200,
            ),
            (
                "https://api.crossref.org/works/10.9999/paper-graph-does-not-exist",
                "crossref-not-found.json",
                404,
            ),
        ] {
            let response = FixtureFetch.get(url, "*/*").await?;
            assert_eq!(response.status, status, "{file}");
            assert_eq!(
                response.body,
                std::fs::read(fixtures_dir().join(file))?,
                "{file}"
            );
            assert_eq!(response.retry_after, None);
        }
        Ok(())
    }

    #[tokio::test]
    async fn fetch_ignores_extra_parameters_and_accepts_encoded_doi_paths()
    -> Result<(), ScholarError> {
        for (recorded, equivalent) in [
            (
                "https://api.openalex.org/works/doi:10.18653/v1/N19-1423",
                "https://api.openalex.org/works/doi%3A10.18653%2Fv1%2Fn19-1423?api_key=test-key",
            ),
            (
                "https://api.crossref.org/works/10.18653/v1/N19-1423",
                "https://api.crossref.org/works/10.18653%2Fv1%2Fn19-1423?mailto=test%40example.invalid",
            ),
            (
                "https://export.arxiv.org/api/query?id_list=1706.03762",
                "https://export.arxiv.org/api/query?max_results=1&id_list=1706.03762",
            ),
        ] {
            let expected = FixtureFetch.get(recorded, "*/*").await?;
            assert_eq!(FixtureFetch.get(equivalent, "*/*").await?, expected);
        }
        Ok(())
    }

    #[tokio::test]
    async fn fetch_returns_empty_404_for_unknown_urls() -> Result<(), ScholarError> {
        for url in [
            "https://example.invalid/api/query?id_list=1706.03762",
            "https://export.arxiv.org/api/query?id_list=2401.01234",
            "http://api.crossref.org/works/10.18653/v1/N19-1423",
            "https://api.openalex.org/works/doi:10.18653/v1/unknown?api_key=test-key",
            "not a URL",
        ] {
            let response = FixtureFetch.get(url, "*/*").await?;
            assert_eq!(response.status, 404);
            assert!(response.body.is_empty());
            assert_eq!(response.retry_after, None);
        }
        Ok(())
    }

    #[tokio::test]
    async fn fixture_source_returns_arxiv_and_metadata_only_doi()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = FixtureScholarlySource;
        for (id, title, year, pdf) in [
            (
                "1706.03762",
                "Attention Is All You Need",
                2017,
                "https://arxiv.org/pdf/1706.03762v7",
            ),
            (
                "1810.04805",
                BERT_TITLE,
                2018,
                "https://arxiv.org/pdf/1810.04805v2",
            ),
        ] {
            let work = source.lookup(&parse_identifier(id)?).await?;
            assert_eq!(work.title, title);
            assert_eq!(work.year, Some(year));
            assert_eq!(work.oa_pdf_url.as_deref(), Some(pdf));
            assert_eq!(work.arxiv_id.as_ref().map(ArxivId::as_str), Some(id));
            assert_eq!(work.source, SourceKind::Arxiv);
        }

        let doi = parse_identifier("https://doi.org/10.18653/v1/N19-1423")?;
        let work = source.lookup(&doi).await?;
        assert_eq!(work.title, BERT_TITLE);
        assert_eq!(work.year, Some(2019));
        assert_eq!(
            work.doi.as_ref().map(domain::values::Doi::as_str),
            Some(BERT_DOI)
        );
        assert_eq!(work.authors, BERT_AUTHORS);
        assert_eq!(work.source, SourceKind::Crossref);
        assert_eq!(work.referenced_works.len(), 3);
        assert_eq!(work.oa_pdf_url, None);
        Ok(())
    }

    #[tokio::test]
    async fn fixture_source_reports_unknown_identifiers() -> Result<(), Box<dyn std::error::Error>>
    {
        for input in ["2401.01234", MISSING_DOI] {
            let identifier = parse_identifier(input)?;
            assert_eq!(
                FixtureScholarlySource.lookup(&identifier).await,
                Err(ScholarError::NotFound)
            );
        }
        Ok(())
    }
}
