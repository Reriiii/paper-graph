# T102 workspace safety review

Reviewed the Rust workspace on 2026-12-13 against Principles II–IV, FR-009,
FR-012–014 and FR-030–032. The review followed inputs from upload or import
through extraction, storage, indexing, retrieval, prompting, rendering and
saved notes. It included the local HTTP boundary, graph evidence and developer
tools. [T061](T061-ingestion-safety.md) covers the earlier extractor and upload
review in detail.

## Findings and fixes

| Severity | Checklist and location | Failure scenario | Resolution and regression coverage |
|---|---|---|---|
| High | 2, resource limits · `crates/notebook/src/validate.rs:115`, `crates/notebook/src/prompt.rs:85` | A short repeated marker in a long response could produce hundreds of thousands of copies of a paper title and excerpt, exhausting memory and creating a large database transaction. | Validation stops before copying a 513th citation. Titles in prompts and snapshots are bounded to 1,024 characters and quotes to 300. The service propagates failure before saving an answer. `crates/notebook/tests/answer_validation.rs` covers the boundary. Applied `err-result-over-panic`. |
| Medium | 5, citation validation · `crates/notebook/src/analysis.rs:59` | A malformed marker containing trailing whitespace could pass a second, looser parser, leaving a summary section with no resolved passage. | Section validation now consumes the shared validated answer and rejects uncited paragraphs. `crates/notebook/tests/analysis.rs` covers malformed and unknown markers, a missing section and citations from a different paper. |
| Medium | 5, rendering · `crates/web/src/components/markdown.rs:189`, `crates/web/src/components/citation.rs:9` | Entity decoding in Markdown could turn text into a citation button for a source the answer never retrieved. Freeform notes also had no backing evidence for such buttons. | The UI now checks decoded marker IDs against the resolved citation set before emitting a button. Other IDs remain ordinary escaped text. The Markdown test `entity_decoding_cannot_create_a_chip_for_an_unretrieved_source` covers both cases. |
| Medium | 5, saved citations · `crates/store/src/notes.rs:271`, `crates/store/src/notes.rs:378` | Saving a comparison supplied by the browser could attach stale, altered or unrelated excerpts to a note. | Validate shape, topic membership, paper, marker identity, page and quote inside the save path. A failed check rolls back the note. Saved cells reference markers and resolve nullable passage links on read. The HTTP test in `crates/web/tests/notes.rs` exercises altered excerpts and cross-topic saves. |
| High | 5, cached graph evidence · `crates/store/src/connections.rs` | Reprocessing can remove passages before the next graph rebuild. A cached similarity description could still appear with invalid citations in that interval. | The store checks that cached evidence still points to body passages from both endpoints when reading and writing a description. The HTTP graph regression covers passage replacement. |

No critical or high finding remains open in this review.

## Checklist

| Item | Result and evidence |
|---|---|
| 1. Panics, Unicode, arithmetic and recursion | Reviewed production paths separately from test assertions. Prompt and Markdown scanners iterate text, numeric marker lookup uses checked subtraction and slice access, and graph evidence uses checked UTF-8 ranges. Chunking uses checked offsets, a cumulative heading budget and a 20,000-passage ceiling. PDF parsing runs in a supervised process. Typed failures propagate through the repositories, model adapter and HTTP layer. Applied `err-no-unwrap-prod`, `perf-iter-over-index` and `err-question-mark`. |
| 2. Resource limits and timeouts | Uploads count bytes before writing each part and cap file count and scalar fields. PDF defaults are 50 MB, 500 pages and 50 MiB extracted text. The subprocess checks page, text, block and output limits. Its timeout kills and reaps the child. SQLite uses the blocking pool. Model calls and individual stream reads have timeouts. Ask caps accumulated response bytes. The new citation limit addresses additional allocation after generation. See residual limits below. |
| 3. Network and redirects | `crates/scholar/src/lib.rs:286` disables proxies and automatic redirects. It checks HTTPS literals and filters resolved addresses used by the connector. `crates/scholar/src/download.rs:166` applies one 120-second budget and rechecks each of up to five hops. Declared and actual sizes, media types and PDF signatures are checked. Metadata has a 5 MiB response limit. Offline downloader tests exercise blocked addresses, redirect limits, stalled bodies and partial-file cleanup. |
| 3. Local HTTP boundary | `crates/web/src/main.rs` binds IPv4 loopback. The guard wraps routes, assets and fallback. `crates/web/src/guard.rs:35` requires a local authority and listener port, rejects duplicate Host values and checks Origin and cross-site metadata on writes and WebSocket upgrades. Clients without Origin remain supported. See `crates/web/tests/guard.rs`. |
| 4. File storage | `crates/store/src/files.rs` uses generated hash names and revalidates database names before joining paths. Submitted names are sanitized display data. Uploads use temporary paths, extracted JSON uses numeric IDs, and PDF serving checks the raw numeric route and sets PDF type, nosniff and a restrictive content policy. Data, uploads, databases and local secrets are ignored by Git. |
| 5. Prompt separation and side effects | `crates/notebook/src/prompt.rs:30` limits context to ten passages, escapes delimiter characters and sends source data, history and questions separately from fixed instructions. Comparison aspects enter data and schema fields. Metadata extraction also escapes its page block. The OpenAI adapter supplies no tools and disables provider storage. Source content cannot select local file names or execute commands. |
| 5. Rendering and grounding | Markdown escapes raw tags and attribute values, restricts link schemes and renders images as labels. Comparison text is escaped by Leptos. Unknown model IDs are removed, unsupported findings become “Not reported”, and citations must match their paper. Deleted passages lose the live link while preserving the original excerpt. The validator and UI changes above cover malformed and decoded IDs. |
| 6. Unsafe Rust | The workspace forbids unsafe code. The web crate and xtask inherit the workspace lint. The remaining application libraries also declare the prohibition at their roots. No project unsafe block was found. |

## Verification boundaries

The review used source inspection and local fixtures. The notebook analysis
suite passed its three offline cases. The workspace and SSR test runs cover
the remaining regression targets. Live provider behavior, live DNS, third-party
parser internals and OS memory exhaustion were outside this review. Source-ID
checks establish passage identity. A researcher must still judge whether a
passage supports the wording of a claim.

Three existing limits from T061 remain. A compressed PDF can expand inside
the parser before the parent receives text (F4, medium). A multipart header
can buffer up to the aggregate route limit before the parser yields a field
(F5, medium). The developer-only extraction example runs without the server's
child supervisor (F9, low). See T061 for the controls currently in place.
