# Scholarly API fixtures

These response bodies were recorded on **2026-12-13** with HTTP GET requests. The requests sent no API key or contact email.

| Fixture | Request URL | HTTP status | Test case |
| --- | --- | --- | --- |
| `arxiv-1706.03762.atom.xml` | `https://export.arxiv.org/api/query?id_list=1706.03762` | 200 | Parse Attention Is All You Need metadata and its versioned PDF link. |
| `arxiv-1810.04805.atom.xml` | `https://export.arxiv.org/api/query?id_list=1810.04805` | 200 | Parse BERT metadata and its versioned PDF link. |
| `arxiv-not-found.atom.xml` | `https://export.arxiv.org/api/query?id_list=9999.99999` | 200 | Treat an Atom feed with zero entries as an unknown arXiv ID. |
| `openalex-work-N19-1423.json` | `https://api.openalex.org/works/doi:10.18653/v1/N19-1423` | 200 | Look up BERT by its ACL DOI and read 50 `referenced_works`. The best OA location has a null `pdf_url`, and another OA location in `locations[]` contains the arXiv PDF. |
| `openalex-work-arxiv-1706.03762.json` | `https://api.openalex.org/works/doi:10.48550/arxiv.1706.03762` | 200 | Read 94 `referenced_works` and search all OA `locations[]` for a PDF when `best_oa_location.pdf_url` is null. One of those locations contains `https://arxiv.org/pdf/1706.03762`. |
| `openalex-not-found.json` | `https://api.openalex.org/works/doi:10.9999/paper-graph-does-not-exist` | 404 | Map a JSON error body to an unknown DOI. |
| `crossref-work-N19-1423.json` | `https://api.crossref.org/works/10.18653/v1/N19-1423` | 200 | Read DOI metadata from the Crossref `message` envelope for the metadata-only import when OpenAlex is disabled. |
| `crossref-not-found.json` | `https://api.crossref.org/works/10.9999/paper-graph-does-not-exist` | 404 | Map a 404 to an unknown DOI. The body is the plain text `Resource not found.` despite the `.json` filename. |

## Metadata reuse

- arXiv API metadata is released under CC0. [arXiv API Terms of Use](https://info.arxiv.org/help/api/tou.html)
- OpenAlex metadata is released under CC0. [OpenAlex data download and license](https://docs.openalex.org/download-all-data)
- Crossref's factual bibliographic metadata is generally outside copyright protection. [Crossref terms](https://www.crossref.org/terms/)

## Re-recording

Run these commands in an empty scratch directory. They send a generic User-Agent and print the HTTP status for each saved body, including the two 404 responses. Check the statuses and fixture cases above before replacing the checked-in files, then update the recording date and run the offline fixture test.

```powershell
$fixtureCurlArgs = @('-sS', '-A', 'paper-graph-fixture-recorder/1.0', '-w', '%{http_code}\n')
curl.exe -q @fixtureCurlArgs -o arxiv-1706.03762.atom.xml 'https://export.arxiv.org/api/query?id_list=1706.03762'
curl.exe -q @fixtureCurlArgs -o arxiv-1810.04805.atom.xml 'https://export.arxiv.org/api/query?id_list=1810.04805'
curl.exe -q @fixtureCurlArgs -o arxiv-not-found.atom.xml 'https://export.arxiv.org/api/query?id_list=9999.99999'
curl.exe -q @fixtureCurlArgs -o openalex-work-N19-1423.json 'https://api.openalex.org/works/doi:10.18653/v1/N19-1423'
curl.exe -q @fixtureCurlArgs -o openalex-work-arxiv-1706.03762.json 'https://api.openalex.org/works/doi:10.48550/arxiv.1706.03762'
curl.exe -q @fixtureCurlArgs -o openalex-not-found.json 'https://api.openalex.org/works/doi:10.9999/paper-graph-does-not-exist'
curl.exe -q @fixtureCurlArgs -o crossref-work-N19-1423.json 'https://api.crossref.org/works/10.18653/v1/N19-1423'
curl.exe -q @fixtureCurlArgs -o crossref-not-found.json 'https://api.crossref.org/works/10.9999/paper-graph-does-not-exist'
```

For live Crossref queries, the optional polite-pool `mailto` must come from the local `scholarly.crossref_mailto` setting. Keep personal contact information out of the checked-in commands and fixture URLs.
