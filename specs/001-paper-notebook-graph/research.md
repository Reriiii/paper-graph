# Phase 0 Research: Paper Notebook with Connection Graph

**Feature**: [spec.md](./spec.md) | **Plan**: [plan.md](./plan.md) | **Date**: 2026-12-12

Every technology decision below follows constitution Principle I (Rust only). Each native
(non-Rust) dependency is listed again in the plan's Complexity Tracking. Versions marked
*verify* must be confirmed with the `crate-vetting` skill in the Setup phase. They were checked
against public sources on 2026-12-12, but crate versions move.

---

## R1. Full-stack Rust web framework (server + browser UI)

- **Decision**: **Leptos 0.8** (latest seen: 0.8.20), SSR + hydration, integrated with **Axum**
  through `leptos_axum` 0.8.x, built with **cargo-leptos**. Styling: hand-written CSS, so no
  Tailwind or Node toolchain.
- **Rationale**: Leptos has the most mature full-stack story in Rust: server functions,
  Suspense-based streaming SSR, first-class Axum integration, and a WebSocket server-function
  protocol for streaming (verified in the official `websocket` example). A single crate
  compiles to both the server binary and the WASM client, so domain types are shared across
  the wire. This is a direct payoff of Principle I.
- **Alternatives considered**:
  - *Dioxus 0.7*: its server functions were revamped with Axum integration and it is viable,
    but it is less proven for streaming SSR with Suspense, and its strength (desktop/mobile)
    isn't needed here.
  - *Tauri desktop app*: the spec asks for a website opened in the browser (FR-030). Tauri
    would add a webview shell without benefit.
  - *Yew*: client-only SPA with no integrated server functions; more glue code needed.

## R2. HTTP server and local-only access

- **Decision**: **Axum 0.8** on **Tokio**. Bind to `127.0.0.1` only (configurable port,
  default 7878). Every request goes through a **localhost guard** middleware that:
  1. rejects requests whose `Host` header is not `127.0.0.1:<port>` or `localhost:<port>`.
     This blocks **DNS-rebinding** attacks, where a malicious website points its own domain
     at 127.0.0.1.
  2. rejects state-changing requests (POST/PUT/PATCH/DELETE, which includes all server
     functions) whose `Origin` header is present and not the app's own origin. This blocks
     **cross-site request forgery** from other tabs.
- **Rationale**: FR-030 says "reachable only from that computer, no login". Binding to
  loopback stops other devices, but the browser itself is a bridge: any website you visit
  can send requests to `localhost`. Host and Origin validation close that gap without
  needing a login.
- **Alternatives considered**: a per-session random token in a cookie. Kept as a later
  hardening option; Host + Origin checks are enough for a single-user loopback app.

## R3. Storage, keyword search, and vector search

- **Decision**: one **SQLite** database file through **rusqlite 0.40** with the `bundled`
  feature (SQLite compiled from source by `libsqlite3-sys` 0.38). Uses:
  - normal tables for all entities (see [data-model.md](./data-model.md)),
  - **FTS5** virtual table for keyword/phrase search with BM25 ranking,
  - passage **embeddings stored as BLOBs** (little-endian `f32`, 512 dims), searched by
    **exact brute-force cosine similarity in Rust**.
  - Migrations: embedded SQL files (`include_str!`) applied by a small runner that tracks
    `PRAGMA user_version`. No migration crate.
- **Verify in Setup**: that the bundled build includes FTS5 (spike test: `CREATE VIRTUAL TABLE t
  USING fts5(x)`). If not, set `LIBSQLITE3_FLAGS="-DSQLITE_ENABLE_FTS5"` in `.cargo/config.toml`
  `[env]`. Fallback if that fails: **tantivy** (pure Rust) for keyword search.
- **Rationale**:
  - Single-user local app, so an embedded database is the right fit: no server, one file to
    back up, and transactions keep papers, passages and search index consistent.
  - Scale check: spec assumes ≤ 2,000 papers. About 35 passages per paper gives ~70k
    passages, and at 2 KB each (512 × f32) that's ~140 MB of vectors. A topic of 500 papers
    is ~17.5k passages, and brute-force cosine over 17.5k × 512 is about 9M multiply-adds,
    which takes milliseconds. So a vector index (HNSW etc.) isn't needed (YAGNI). It's also
    exact, which makes retrieval tests deterministic.
  - Embedding dimension 512: OpenAI's v3 embedding models support shortening vectors via the
    `dimensions` parameter, which cuts storage and compute ~3× versus the default.
- **Alternatives considered**:
  - *Turso (pure-Rust SQLite rewrite)*: the project README says it is "under heavy development
    and not ready for production use" (latest release seen v0.6.x). Rejected for now. Revisit
    later: it would remove the C dependency with almost no schema change.
  - *redb + tantivy* (all pure Rust): no SQL or relational queries. Topic/paper/connection
    queries and migrations would have to be written by hand. Much more code for one user.
  - *LanceDB / Qdrant*: vector databases are overkill at this scale and add heavy
    dependencies or a separate service.
  - *sqlx*: async and has migrations, but its compile-time query checking needs a live DB or
    an offline cache in every build, which complicates parallel agent workflows. rusqlite plus
    `spawn_blocking` is simpler and gives direct FTS5/BLOB control.
- **Spike result (T008, 2026-12-12)**: The in-memory test created an FTS5 table, inserted two
  rows, and returned exactly the expected `MATCH` row with a finite `bm25(t)` score. It passed
  with `rusqlite` 0.44.0, `libsqlite3-sys` 0.41.0, and bundled SQLite 3.55.0 without
  `LIBSQLITE3_FLAGS`.

## R4. PDF text extraction (untrusted input)

- **Decision**: **pdf_oxide 0.3.x** (*verify*: version, license, maintenance), which is pure
  Rust and has reading-order strategies (XY-Cut, structure tree, geometric) that handle
  **two-column academic layouts**. Extraction runs in an **isolated child process**: the
  `paper-graph` binary re-invokes itself as `paper-graph extract <file>`. The parent enforces
  a timeout (120 s), an output-size cap, and the 50 MB / 500-page limits (FR-009), and
  receives JSON (pages → text blocks with page numbers).
- **Rationale**:
  - Principle III requires that malformed files never crash the app (FR-032, SC-008). Our own
    code can avoid panics, but a third-party parser can still panic, recurse until the stack
    overflows (which *aborts* the process and cannot be caught), or allocate without bound.
    A child process contains all of these: the worst case is one "failed" paper.
  - Re-invoking the same binary needs no second executable or IPC library.
  - Process start-up cost (~tens of ms) is negligible next to the 2-minute budget (SC-001).
- **Verify in Setup**: run the candidate on a fixture set of 10 real open-access papers
  (two-column, equations, scanned) and check reading order and reference-section extraction.
  Fallback crate: `pdf-extract` (built on `lopdf`, pure Rust).
- **Alternatives considered**:
  - *pdfium-render / MuPDF bindings*: native C/C++ (MuPDF is AGPL). Rejected under Principle I
    while a pure-Rust option works.
  - *GROBID* (best-in-class for paper structure): a Java service. Rejected by Principle I.
  - *oxidize-pdf*: listed with "basic" text extraction in third-party comparisons.
  - *pdfpurr*: its default features pull in C (openjpeg).
- **OCR**: out of scope (spec edge case). Pages with no text layer → paper status `failed`,
  reason "no extractable text".
- **Spike result (T009, 2026-12-12)**
  - Compared pdf_oxide 0.3.78's `extract_text` default with `to_plain_text` and
    `ReadingOrderMode::ColumnAware` (XY-Cut). Timings are one Windows release run per mode,
    including file reads and extraction, measured before printing.
  - **ResNet** (`1512.03385.pdf`, 12 pages, CVPR two-column) took 161 ms default and
    162 ms XY-Cut. The default generally kept the body columns together and preserved
    abstract → sections → references. Page 1 still put part of the title and the right
    column's introduction continuation before the opening introduction paragraph. Figure 1's
    caption and the page 3 residual equation were readable. Plot labels added noise, and
    the arXiv margin stamp interrupted the introduction. XY-Cut mixed plot labels and the
    caption into the abstract line by line. The default found 50 entries on page 9.
  - **BERT** (`1810.04805.pdf`, 16 pages, ACL two-column) took 157 ms default and 161 ms
    XY-Cut. The default kept the abstract and opening introduction prose together, and
    sections proceeded through the conclusion to references. Title and author fragments
    spilled into the body, the arXiv stamp and footnotes remained, and Figure 1's caption
    was readable amid diagram labels. The SQuAD span probabilities lost their fraction
    layout. XY-Cut appended right-column feature-based and fine-tuning prose to individual
    abstract lines. The default found 53 author-year entries starting on page 10.
  - **Transformer** (`1706.03762.pdf`, 15 pages, NeurIPS single-column control) took 146 ms
    default and 137 ms XY-Cut. Both kept the running prose and section sequence through
    references. XY-Cut kept the title and abstract heading together better. The default
    retained readable figure captions, but the arXiv stamp interrupted the abstract, page
    numbers and footnotes remained, and the scaled dot-product equation split across lines.
    The default found 40 entries starting on page 10. Across all three papers, XY-Cut joined
    the reference heading to adjacent text, so the standalone-heading heuristic missed it.
  - `truncated.pdf` (first 300 KB of ResNet) and `garbage.pdf` (PDF header plus random bytes)
    each returned `Invalid cross-reference table` in both modes, with no observed panic or
    hang. Truncation returned in 212–214 ms and garbage in under 1 ms. Both batch runs
    processed later inputs and exited 1. All three papers reported `encrypted=false`, so
    the spike needed neither `legacy-crypto` nor `icc`.
  - **Verdict — keep pdf_oxide** for US1 with its `extract_text` reading order and default
    features disabled. Keep R4's subprocess and resource limits, including for the unmaintained
    `ttf-parser` on the font parsing path. This was a three-paper sample of the planned ten.
    Equation observations were spot checks, and equation fidelity and scanned PDFs still need
    dedicated evaluation.

## R5. Language model and embeddings (OpenAI)

- **Decision**: **async-openai** (current release, `responses` + `embedding` features,
  *verify* version) using the **Responses API** with streaming for answers and analyses, and
  the Embeddings API for passages.
  - TLS: feature `rustls-no-provider` + **`ring`** crypto provider installed at start-up.
    The default `rustls` feature bundles `aws-lc-rs`, whose Windows build needs CMake + NASM.
  - **Models are configuration, not code** (FR-034), with two roles:
    - `answer_model`: Q&A and analyses.
    - `utility_model`: metadata extraction from first pages, similarity-link descriptions.
    - Default for both: a **cost-efficient model** ("comport model" in the spec). Current
      third-party price lists name **`gpt-6-luna`** as OpenAI's lowest-priced model
      ($0.10 / $0.50 per 1M input/output tokens). *Verify* against OpenAI's model list on
      first run: the app calls the Models endpoint at start-up and reports an unknown model
      clearly.
  - Embeddings: **`text-embedding-3-small`** with `dimensions = 512`, $0.02 per 1M tokens per
    aggregators (*verify*). Rough cost: one 20-page paper ≈ 13k tokens ≈ $0.0003 to embed.
- **Rationale**: async-openai is the most complete Rust OpenAI client. It covers Responses
  streaming (verified in its `responses-stream` example), embeddings, and usage fields for
  cost tracking (FR-033). All model calls go through two traits, `LanguageModel` and
  `Embedder`, with deterministic **stub implementations** for tests (Principle IV: no network
  or keys in `cargo test`).
- **Alternatives considered**: a hand-written reqwest client (more code to maintain; not
  justified); Chat Completions API (still supported, but Responses is OpenAI's current primary
  API for new work).

## R6. Scholarly metadata, identifiers, and references

- **Decision**: three small HTTP clients behind one `ScholarlySource` trait:
  1. **arXiv API** (`export.arxiv.org`, Atom XML; no key): metadata + PDF for arXiv IDs.
  2. **OpenAlex** (requires a free API key since 2026-02-13; $1/day free budget): for DOIs,
     returns metadata, **`referenced_works`** (the reference list as identifiers), and
     open-access PDF locations. Optional but recommended: it gives the most accurate
     "cites" links (SC-009).
  3. **Crossref REST** (no key; polite pool via a `mailto` the *owner* configures): DOI
     metadata fallback when no OpenAlex key is configured. Without OpenAlex, a DOI with no
     known open PDF → "metadata only" state (FR-003).
  - All three are rate-limited client-side (Crossref ~100 requests / 5 min) and retried with
    backoff. Responses are cached in SQLite, so re-imports cost nothing.
  - **Open-access PDF downloads are an SSRF surface**: OpenAlex can return a PDF URL on any
    host. The downloader therefore allows only `https`, resolves DNS and rejects
    loopback/private/link-local addresses (including `169.254.169.254` and IPv6 equivalents),
    re-checks after **every redirect** (≤ 5), caps the body at 50 MB while streaming, and
    requires the `%PDF-` magic before saving (checklist of the `ingestion-safety-review` skill).
    URLs typed by the user are never fetched directly. They are only parsed for a DOI or
    arXiv ID.
- **Reference extraction for every paper** (works offline, needs no key): find the
  References/Bibliography section in the extracted text, split it into entries, and pull out
  DOIs and arXiv IDs by pattern. Unidentified entries keep their raw text plus a parsed guess
  at title/authors/year.
- **Rationale**: identifiers give near-exact matching. OpenAlex alone covers metadata,
  references and open-access PDFs, so it replaces Crossref + Unpaywall when a key is present.
  Local parsing makes the graph work for uploaded PDFs with no identifier and with no keys at all.
- **Alternatives considered**: *Semantic Scholar API* (references endpoint; ~100 requests /
  5 min without a key): a possible later fallback, but not needed alongside OpenAlex.
  *Unpaywall*: redundant with OpenAlex OA locations.
- **Privacy**: the Crossref `mailto` and OpenAlex key are read from the owner's local config
  (see [contracts/config.md](./contracts/config.md)). They are never hard-coded or logged.

## R7. Connection detection (graph edges)

- **Decision**:
  - **Cites (directed)**: for each paper's references, match against papers in the same topic:
    (1) exact DOI / arXiv ID / OpenAlex ID → match; (2) otherwise a normalized title
    similarity (lowercase, strip punctuation, token Jaccard ≥ 0.85), plus publication year
    within ±1, plus first-author surname match. If more than one candidate qualifies,
    **no link is created** (spec edge case: no guessing). Evidence = reference entry text,
    plus the citing sentence when the in-text marker (`[12]`, `(Smith et al., 2020)`) can be
    located (best effort).
  - **Similar content (undirected)**: paper vector = normalized mean of its passage embeddings.
    Cosine similarity between topic papers. Keep the top-5 per paper above the threshold
    (default **0.55**, user-adjustable; *calibrate* on the graph fixtures). Evidence text is
    generated **lazily** the first time a link is opened, then cached. This avoids paying for
    descriptions nobody reads.
- **Rationale**: identifier matching gives high precision for SC-009 (≥ 95% correct "cites"
  links). The ambiguity rule keeps precision high when matching by title. Similarity needs no
  extra API calls, because it reuses the stored embeddings.

## R8. Graph layout and rendering

- **Decision**: a **Fruchterman–Reingold force layout implemented in the `graph` crate**
  (~150 lines, seeded so it's deterministic). Positions are computed on the server, stored,
  and recomputed incrementally when papers change. Pinned positions (user-dragged) are kept.
  The browser renders **SVG via Leptos** with pan/zoom (viewBox transform), node selection,
  neighborhood focus, and filtering in WASM. Node size = degree. "Cites" edges get arrows;
  "similar" edges are dashed.
- **Rationale**: at ≤ 500 nodes, an O(n²) force layout runs in well under a second, and SVG
  handles a few thousand elements interactively (SC-004: interactive within 3 s for 100
  papers). Writing it ourselves avoids every weak dependency choice listed below.
- **Alternatives considered**: *forceatlas2* crate: **AGPL-3.0** and requires nightly. Rejected
  under the constitution's license rule. *fdg*: unclear maintenance. *JS libraries
  (Cytoscape, sigma.js)*: rejected by Principle I. *Canvas/WebGL*: unnecessary at this scale;
  SVG is simpler and accessible.

## R9. Retrieval, grounding, and citation format

- **Decision**:
  - **Chunking**: ~350-token passages with ~50-token overlap, never crossing a section
    heading, each recording page number(s) and character offsets.
  - **Hybrid retrieval**: FTS5 BM25 top-50 + vector top-50, merged by **Reciprocal Rank
    Fusion** (k = 60) → top-10 passages for answering.
  - **Relevance gate before any model call**: if no FTS hit and the best cosine is below the
    refusal threshold, reply "not found in your papers" without calling the model (SC-003,
    and saves cost).
  - **Answer format**: passages are sent inside clearly delimited `<source id="S3">…</source>`
    blocks, separate from the instructions (Principle III / FR-031). The model streams plain
    text with inline markers `[S3]`, or the single token `NOT_FOUND`. After streaming, the
    server **validates every marker against the retrieved set** (FR-014): unknown markers
    are removed and the answer flagged, and paragraphs with no citation are marked
    "uncited". Full grammar: [contracts/answer-format.md](./contracts/answer-format.md).
  - Rendering: Markdown with raw HTML disabled (escaped). Nothing in model output can
    inject markup or scripts.
- **Rationale**: plain text with inline markers streams naturally, so the first words appear
  within 5 s (SC-005). Structured JSON output can't be shown progressively as easily.
  Validating against the retrieved set means citations can't point to invented passages.

## R10. Background processing and resilience

- **Decision**: an in-process **job runner** (Tokio tasks) backed by a `jobs` table. At most
  2 ingest jobs run concurrently (configurable). Each job is idempotent per stage: extract →
  metadata → chunk → embed → references → connections. On start-up, any job left `running`
  is marked `failed`, and its paper shows "Processing interrupted, retry" (spec edge case).
  The UI sees progress through polling or a server-function stream.
- **Rationale**: no external queue is needed for one user. Persisting job state gives the
  "never stuck in processing" guarantee.

## R11. Cost tracking and spending limit (FR-033)

- **Decision**: each model call records a `usage_record` (operation, topic, model, input and
  output tokens, estimated cost). Prices come from a **price table in the config file**
  (prices change; nothing hard-coded). A monthly spending limit is checked before each paid
  call. When reached, paid operations are refused with a clear message. Keyword search,
  browsing and the graph keep working.

## R12. Testing strategy (Principle IV)

- **Decision**:
  - Unit tests per crate. **Integration tests** call server functions and HTTP routes
    in-process via `tower::ServiceExt::oneshot`, with no browser.
  - **Stubs**: `StubLanguageModel` (scripted outputs), `HashEmbedder` (deterministic
    bag-of-words hashing into 512 dims, so similar text gives similar vectors offline), and
    `FixtureScholarlySource` (recorded JSON/Atom responses under `fixtures/scholar/`).
  - **Grounding fixtures** under `fixtures/grounding/` using the `grounding-eval` convention
    (citations anchored by `contains` text, plus must-refuse cases).
  - **Graph fixtures**: a small topic with known citation relationships, for SC-009.
  - **PDF fixtures**: small license-safe PDFs, including malformed, password-protected,
    no-text-layer and oversized (generated) cases, for SC-008.
  - Live-model evals are `#[ignore]` or behind feature `live-eval`, so default `cargo test`
    runs offline.
  - Browser end-to-end automation is deferred. If added later, use a Rust WebDriver client
    (`fantoccini`), not a JS tool (Principle I).

## R13. Toolchain and dev automation

- **Decision**: stable Rust pinned in `rust-toolchain.toml` (pin the exact version installed
  in Setup; rust-skills targets Rust 1.100), edition 2024, target `wasm32-unknown-unknown`,
  `cargo-leptos` (installed via `cargo install --locked`). Dev automation lives in an
  **`xtask`** crate (`cargo xtask check` = fmt + clippy + tests; `cargo xtask fixtures` =
  generate synthetic PDF fixtures) per Principle I. Workspace-level `[lints]` sets
  `unsafe_code = "forbid"` and clippy defaults at warn, with CI-style `-D warnings`.

---

## Sources (checked 2026-12-12)

- Leptos 0.8.20 / leptos_axum 0.8.x: https://docs.rs/crate/leptos/latest, https://docs.rs/leptos_axum/0.8.9/src/leptos_axum/lib.rs.html
- Leptos WebSocket server-function protocol (official example): https://github.com/leptos-rs/leptos/blob/main/examples/websocket/src/websocket.rs
- Dioxus vs Leptos 2026: https://www.pistack.xyz/posts/2026-08-29-dioxus-vs-yew-vs-leptos-rust-wasm-frameworks-comparison/
- rusqlite 0.40 features: https://docs.rs/crate/rusqlite/0.40.0/features ; libsqlite3-sys: https://docs.rs/crate/libsqlite3-sys/latest
- Turso status: https://github.com/tursodatabase/turso
- pdf_oxide: https://docs.rs/crate/pdf_oxide/0.2.6/source/README.md ; reading order: https://docs.rs/crate/pdf_oxide/0.3.35/source/src/layout/reading_order.rs
- pdfpurr (C dependency via openjpeg): https://docs.rs/crate/pdfpurr/latest
- async-openai TLS backends + Responses streaming: https://github.com/64bit/async-openai/blob/main/async-openai/README.md
- OpenAI pricing (third-party): https://www.nops.io/blog/openai-api-pricing/ ; embeddings: https://aimodelwatch.dev/embeddings
- OpenAlex API keys required from 2026-02-13: https://groups.google.com/g/openalex-users/c/rI1GIAySpVQ ; https://developers.openalex.org/api-reference/authentication
- Semantic Scholar API limits: https://semanticscholar.org/product/api
- forceatlas2 (AGPL-3.0, nightly): https://lib.rs/crates/forceatlas2 ; fdg: https://github.com/skylinecc/fdg

## Dependency vetting (2026-12-12)

The 30 rows cover `[workspace.dependencies]`. Versions come from `Cargo.lock` when
compatible with the direct requirement, otherwise from the newest matching stable
release in the cached crates.io index. Release dates are UTC and refer to the version
shown. The review used the supplied `cargo info` and RustSec snapshots, cached release
metadata, and the published manifests and API source. Live repository activity, download
counts, issue metrics, and upstream fuzzing coverage were unavailable offline. Declared
minimum Rust versions fit Rust 1.100.1. The skeleton passed the Windows/MSVC SSR and
`wasm32-unknown-unknown` hydration checks. Candidates still awaiting integration were
reviewed from source.

Pure Rust refers to the selected features on the planned targets. Rust bindings to
standard OS and browser APIs are identified where relevant.

| Capability | Crate (version) | Pure Rust | License | Maintained | Why chosen / alternatives rejected |
|---|---|---|---|---|---|
| Full-stack UI | `leptos` (0.8.23) | Yes | MIT | Leptos release 2026-10-31 | Adopt for streaming SSR, server functions and `hydrate_body` (R1). Direct unsafe is in optional `subsecond` hot patching, disabled here. |
| Full-stack UI | `leptos_axum` (0.8.10) | Yes | MIT | Leptos release 2026-06-25 | Adopt for `LeptosRoutes` and route generation on Axum (R1–R2). Forbids unsafe. |
| Full-stack UI | `leptos_meta` (0.8.7) | Yes | MIT | Leptos release 2026-09-26 | Adopt for shell title and metadata through `provide_meta_context`. Forbids unsafe. |
| Full-stack UI | `leptos_router` (0.8.17) | Yes | MIT | Leptos release 2026-10-05 | Adopt for shared SSR and browser routes through `Router`, `Routes` and `Route` (R1). Forbids unsafe. |
| Browser hydration | `wasm-bindgen` (0.2.130) | Yes, generates browser JS glue | MIT OR Apache-2.0 | wasm-bindgen release 2026-10-30 | Adopt to export the Rust hydration entry point. Runtime internals use unsafe for ABI conversions and JS bindings. Match the CLI version. |
| Browser hydration | `console_error_panic_hook` (0.1.7) | Yes, browser console bindings | Apache-2.0 OR MIT | Last release 2021-10-11 | Retain for hydration diagnostics via `set_once`. No direct unsafe found. The small hook runs on panic and has a stale release cadence. |
| HTTP server | `axum` (0.8.9) | Yes | MIT | Tokio project release 2026-04-14 | Adopt for `Router`, multipart upload and WebSocket extraction with Leptos (R1–R2). No direct unsafe found. |
| HTTP server | `tokio` (1.54.2) | Yes, OS bindings for I/O and processes | MIT | Tokio project release 2026-12-11 | Adopt for Axum, the R10 job runner and the PDF child process. Unsafe underpins scheduling, synchronization and platform I/O. |
| HTTP middleware and tests | `tower` (0.5.3) | Yes | MIT | Tokio project release 2026-01-12 | Adopt for composable middleware and `ServiceExt::oneshot` in-process route tests (R2, R12). Forbids unsafe. |
| HTTP middleware | `tower-http` (0.7.1) | Yes | MIT | Tokio project release 2026-08-31 | Adopt `ServeDir` and `TraceLayer` for UI assets and request tracing. Denies unsafe. The unsafe call found is in a Windows filesystem test. |
| Storage and keyword search | `rusqlite` (0.44.0) | No, bundled SQLite C via `libsqlite3-sys` 0.41.0 | MIT, SQLite public domain | rusqlite release 2026-12-10 | Adopt the patched line for embedded transactions and FTS5 (R3). The wrapper uses unsafe for SQLite FFI, handles and callbacks. |
| PDF text extraction | `pdf_oxide` (0.3.78) | Yes with defaults disabled, including Rust compression and image decoders | MIT OR Apache-2.0 | PDFOxide release 2026-09-08 | Adopt with R4 subprocess limits and the fixture spike. `PdfDocument` exposes page text and spans. Unsafe is concentrated in the native-target C ABI exports and optional rendering. The Rust API avoids the C ABI. |
| OpenAI client | `async-openai` (0.43.0) | Rust client, native `ring` through the configured TLS stack | MIT | async-openai release 2026-11-01 | Adopt `responses().create_stream`, embeddings and model lookup behind the R5 traits. The direct unsafe found is in an upstream environment-variable test. |
| TLS | `rustls` (0.23.49) | No with the selected provider, `ring` C/asm | Apache-2.0 OR ISC OR MIT | Rustls release 2026-12-11 | Adopt the stable 0.23 line and install the `ring` provider for outbound TLS (R5–R6). The TLS crate forbids unsafe. |
| TLS crypto provider | `ring` (0.17.14) | No, bundled C and assembly | Apache-2.0 AND ISC | Last release 2025-03-11 | Retain the planned native exception with maintenance review. Unsafe wraps crypto FFI and low-level primitives. Packaged MSVC x64 builds use `cc` and preassembled objects. |
| Scholarly HTTP | `reqwest` (0.13.5) | Rust client, native `ring` for TLS crypto and OS trust-store bindings | MIT OR Apache-2.0 | reqwest release 2026-09-08 | Adopt for streaming and JSON with `rustls-no-provider` (R6). Unsafe adapts connection I/O buffers. Keep the fetch and redirect limits from R6. |
| Scholarly XML | `quick-xml` (0.42.0) | Yes | MIT | quick-xml release 2026-08-22 | Adopt for arXiv Atom with `Reader` or Serde deserialization (R6). Forbids unsafe. Apply the response-size limit before parsing. |
| Scholarly and model JSON | `serde_json` (1.0.157) | Yes | MIT OR Apache-2.0 | Serde project release 2026-12-07 | Adopt for typed JSON from scholarly APIs and the PDF child process (R4–R6). Unsafe supports parser buffers, UTF-8 conversion and raw-value casts. |
| Serialization | `serde` (1.0.230) | Yes | MIT OR Apache-2.0 | Serde project release 2026-12-08 | Adopt `Serialize` and `Deserialize` derives for shared types. Unsafe is used in internal formatting and serialization fast paths. |
| Typed errors | `thiserror` (2.0.21) | Yes | MIT OR Apache-2.0 | dtolnay release 2026-09-23 | Adopt `derive(Error)` for domain and ingestion errors. No direct unsafe found in the library. |
| Application errors | `anyhow` (1.0.105) | Yes | MIT OR Apache-2.0 | dtolnay release 2026-11-23 | Adopt `Context` at binary boundaries. Unsafe implements erased error storage, downcasts and pointer operations. |
| Logging | `tracing` (0.1.44) | Yes | MIT | Tokio project release 2025-12-18 | Adopt structured spans and events for server and ingestion work. Unsafe covers pinned futures, internal string conversion and span internals. |
| Logging | `tracing-subscriber` (0.3.23) | Yes | MIT | Tokio project release 2026-03-13 | Adopt `EnvFilter` and fallible formatter initialization. Unsafe supports subscriber and layer downcasts. |
| Markdown rendering | `pulldown-cmark` (0.13.6) | Yes with defaults disabled | MIT | pulldown-cmark release 2026-10-30 | Adopt the event parser and escape raw HTML events as required by R9. Forbids unsafe with SIMD disabled. |
| Hashing | `sha2` (0.11.3) | Yes, Rust CPU intrinsics and target-specific inline assembly | MIT OR Apache-2.0 | RustCrypto release 2026-11-30 | Adopt `Sha256` for content deduplication (FR-006). Unsafe is in CPU-specific accelerated backends. |
| Time | `time` (0.3.55) | Yes | MIT OR Apache-2.0 | time project release 2026-08-01 | Adopt `OffsetDateTime` and RFC 3339 parsing and formatting for stored timestamps. Unsafe supports internal unchecked constructors and arithmetic invariants. |
| Config | `toml` (1.2.3+spec-1.1.0) | Yes | MIT OR Apache-2.0 | toml-rs release 2026-11-25 | Adopt Serde-backed `from_str` and `to_string` for local config. Forbids unsafe. |
| Config and data paths | `directories` (6.0.0) | Yes, OS directory APIs through `dirs-sys` | MIT OR Apache-2.0 | Last release 2025-01-12 | Retain pending maintenance confirmation before use. `ProjectDirs` resolves standard config and data paths. No direct unsafe found. `dirs-sys` uses unsafe for Windows Known Folder calls. |
| Tests | `insta` (1.49.0) | Yes | Apache-2.0 | mitsuhiko release 2026-10-03 | Adopt as a dev dependency for fixture snapshots (R12). Unsafe projects a pinned scoped-settings future. |
| Tests | `proptest` (1.12.0) | Yes | MIT OR Apache-2.0 | proptest-rs release 2026-10-10 | Adopt as a dev dependency for parser properties and shrinking (R12). Unsafe supports scoped panic hooks and test RNG setup. |
| Async streams | `futures` (0.3.34) | Yes | MIT OR Apache-2.0 | rust-lang/futures-rs, already transitive via async-openai/reqwest | Added in Phase 2 (orchestrator) for `Stream`/`BoxStream`/`BoxFuture` in the `LanguageModel` trait and consuming async-openai streams; `default-features = false`, `std` + `async-await`. In the T007 audit tree, no advisories. |
| Tests | `tempfile` (3.27.0) | Yes, OS bindings via rustix/windows-sys | MIT OR Apache-2.0 | Stebalien/tempfile, already transitive | Added in Phase 2 (orchestrator) as a dev dependency for temporary data dirs in store/web integration tests. In the T007 audit tree, no advisories. |
| Test response bodies (T029, dev-only) | `http-body-util` (0.1.5) | Yes | MIT | hyperium (hyper/axum maintainers) | Adopt as a web dev-dependency to collect response bodies in in-process router tests. Already locked as part of the axum/hyper stack, so no new code enters the build. Alternative `axum::body::to_bytes` also works; kept for `BodyExt::collect`. Vetted 2026-12-13. |
| Author name folding (T036) | `unicode-normalization` (0.1.26) | Yes | (MIT OR Apache-2.0) AND Unicode-3.0 | unicode-rs; 0.1.26 is the newest in the cached index | Adopt for NFKD + `is_combining_mark` diacritic folding in `Author.normalized_name`. Already locked transitively via pdf_oxide/stringprep, so no new code enters the build. Only dependency `tinyvec`. Crate-level `deny(unsafe_code)` with small audited Hangul-decomposition exceptions. No RustSec advisories; it is the advisory-recommended replacement for unmaintained `unic-normal` (RUSTSEC-2025-0082). A hand-written Latin fold table was rejected as incomplete. Vetted 2026-12-13. |

### Flags

- **RustSec report.** The supplied fresh audit covered 468 packages with all workspace
  dependencies and both Leptos build features. It reported zero vulnerabilities and three
  unmaintained dependencies, each with no fixed upgrade in the snapshot.
  - `ttf-parser` 0.25.1 via `pdf_oxide` parses embedded fonts during extraction even
    with rendering disabled. It forbids unsafe, but malformed fonts can still expose
    parser bugs and resource exhaustion. This is the highest-priority maintenance flag.
    Keep R4's child process and limits, exercise malformed PDFs in the fixture spike, and
    track an upstream replacement. [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192)
  - `chrono` 0.4.46 via `pdf_oxide` has lower exposure on the planned extraction path.
    Its calls in the published PDF source obtain or format timestamps for writing,
    reporting, and benchmarks. Track removal or replacement upstream.
    [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543)
  - `paste` 1.0.15 via `either_of` and Leptos is a compile-time proc macro. It has low
    exposure to uploaded documents and remains a build supply-chain concern. Track the
    Leptos dependency change. [RUSTSEC-2024-0436](https://rustsec.org/advisories/RUSTSEC-2024-0436)
- **PDF isolation.** The planned subprocess and time, input, page, and output limits
  reduce the impact of parser crashes and hangs. The child normally runs with the
  app's OS privileges. Keep the extraction-only feature set. Optional native backends
  include PDFium, ONNX Runtime, Little CMS and AWS-LC.
- **SQLite deviation and native build cost.** The workspace uses `rusqlite` 0.44.0 and
  patched `libsqlite3-sys` 0.41.0 in place of R3's 0.40 / 0.38 line affected by
  RUSTSEC-2026-0459. The bundled build script enables `SQLITE_ENABLE_FTS5`. SQLite C and
  `ring` C/asm need the native toolchain and remain the exceptions in the plan's
  Complexity Tracking. The Leptos macro stack and PDF codecs also add compile weight.
  [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459)
- **Direct maintenance.** The older `ring` release matters most because it handles TLS
  crypto. Recheck upstream activity before enabling outbound HTTPS. Check upstream
  maintenance for `directories` before integrating it. The older
  `console_error_panic_hook` only formats and logs browser panics. Reassess it when
  updating the browser stack.
- **Hydration tooling.** The locked `wasm-bindgen` crate and installed `wasm-bindgen`
  CLI both report 0.2.130. Update them in lockstep because the CLI checks the metadata
  schema emitted by the crate. Browser JS glue is generated by the Rust toolchain.
- **Distribution.** No incompatible license was identified among the direct crates or
  their identified bundled components. Preserve applicable notices, including both
  `ring` licenses, the BSD-3-Clause Adobe Glyph List in `pdf_oxide`, and the Bitstream
  Vera notice for any DejaVu fallback fonts shipped through `pdf_oxide`.
  `directories` also brings in `option-ext` 0.2.0 via `dirs-sys`. Its MPL-2.0 license
  is permitted by crate-vetting and carries its own distribution terms.
- **Version families.** The direct `sha2` 0.11 and `tower-http` 0.7 requirements select
  0.11.3 and 0.7.1. The current lock contains transitive 0.10.9 and 0.6.11 respectively.
  Both major lines of `thiserror` are locked, with 2.0.21 matching the direct requirement.
- **Markdown rendering.** Even with default features disabled, the parser emits
  `Html` and `InlineHtml` events. Escape those events in the UI. If the optional HTML
  renderer is enabled, it passes those events through by default.
