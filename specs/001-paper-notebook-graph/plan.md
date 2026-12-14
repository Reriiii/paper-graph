# Implementation Plan: Paper Notebook with Connection Graph

**Branch**: `001-paper-notebook-graph` | **Date**: 2026-12-12 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `/specs/001-paper-notebook-graph/spec.md`

## Summary

A local, single-user, NotebookLM-style website for researchers. Papers (PDF upload or
DOI/arXiv import) are organized into topics, processed into located passages, and used for
**cited Q&A**, **search**, **structured analysis**, and an **interactive graph** of how papers
connect ("cites" from reference lists and identifiers, plus "similar content" from embeddings).

Technical approach (all Rust, per constitution Principle I): a **Leptos 0.8 + Axum** full-stack
app bound to `127.0.0.1` with Host/Origin guards; a single **SQLite** file (FTS5 keyword search
plus brute-force cosine over 512-dim embeddings); **pdf_oxide** text extraction in an isolated
child process; **OpenAI** (Responses API + `text-embedding-3-small`) behind traits, with
offline stubs for tests; **arXiv / OpenAlex / Crossref** for metadata and references; and a
self-written force layout rendered as SVG. Decisions and alternatives: [research.md](./research.md).

The workspace redesign uses shared CSS tokens for the navigation rail, typography, forms,
status labels, focus indicators, and responsive layouts. Leptos resolves the active topic
heading from the existing topic summaries. At phone widths the rail becomes a top header and
the library stacks its source controls with the paper list. Native disclosures group occasional
actions, including paper maintenance and Ask source selection. The existing SSR library test
also checks saved topic headings and the paper-count and upload controls. Browser validation
covers desktop and phone layouts and keyboard navigation.

## Technical Context

**Language/Version**: Rust stable (pin the exact version installed in Setup in `rust-toolchain.toml`), edition 2024. Targets: native (server) and `wasm32-unknown-unknown` (browser).

**Primary Dependencies** (*verify* = confirm version, license and maintenance with `crate-vetting` in Setup):

| Capability | Crate | Pure Rust | Why chosen / alternatives rejected |
|---|---|---|---|
| Full-stack UI + server functions | `leptos` 0.8.x, `leptos_axum` 0.8.x, `leptos_router` | yes | Most mature Rust full-stack + streaming SSR (R1). Dioxus, Yew, Tauri rejected |
| Browser file uploads | [`web-sys` 0.3.107](https://docs.rs/crate/web-sys/0.3.107) | yes | Hydration only. Leptos already uses these wasm-bindgen bindings (MIT OR Apache-2.0, released 2026-10-30). Enable drag-and-drop and multipart form APIs directly to send browser files without copying PDF bytes into WASM. No additional crates or native libraries. |
| HTTP server | `axum` 0.8, `tokio`, `tower`/`tower-http` | yes | Native Leptos integration. Localhost guard middleware (R2) |
| Storage + keyword search | `rusqlite` 0.40 (`bundled`) | **no (C SQLite)** | One embedded file, FTS5, transactions (R3). See Complexity Tracking |
| PDF text extraction | `pdf_oxide` 0.3.x (*verify*) | yes | Multi-column reading order (R4). Fallback `pdf-extract` |
| OpenAI client | `async-openai` (`responses`, `embedding`, `rustls-no-provider`) (*verify*) | yes (TLS: see below) | Responses streaming + embeddings + usage (R5) |
| TLS crypto | `rustls` + `ring` | **no (C/asm in ring)** | Needed for HTTPS. Avoids aws-lc-rs build needs (R5). See Complexity Tracking |
| Scholarly HTTP | `reqwest` (same rustls/ring setup), `quick-xml` (arXiv Atom), `serde_json` | yes (TLS aside) | R6 |
| Serialization / errors / logging | `serde`, `thiserror`, `anyhow` (bin only), `tracing`, `tracing-subscriber` | yes | Typed errors in libraries (Principle III); rust-skills `err-*`, `obs-*` |
| Markdown rendering | `pulldown-cmark` (HTML disabled) | yes | Safe rendering of model output (R9) |
| Hashing / IDs / time | `sha2`, `time` | yes | Content-hash duplicates (FR-006) |
| Config | `toml`, `directories` | yes | contracts/config.md |
| Tests | `tokio` test, `tower::ServiceExt`, `insta` (snapshots, *verify*), `proptest` (parsers, *verify*) | yes | R12 |
| Dev automation | `xtask` crate (workspace member) | yes | Principle I: dev scripts in Rust |

US2–US5 reuse the vetted workspace dependencies from [research.md](research.md).
The web server calls graph, search and notebook directly. Serde JSON carries newline-delimited
answer events across the streaming response and stores graph evidence and comparison tables.
Notebook uses Tokio channels, futures, time and Serde for generation and budget checks.
Graph fixtures use Tokio, Serde and TOML for offline repository and matching tests.

**Storage**: SQLite file `<data_dir>/paper-graph.db` (entities, FTS5, embedding BLOBs), PDFs in `<data_dir>/files/` named by content hash. See [data-model.md](./data-model.md).

**Testing**: `cargo test --workspace`, offline by default: stub LLM and embedder, recorded scholarly fixtures, grounding/graph/PDF fixture sets, in-process HTTP integration tests. Live-model evals are behind `--features live-eval` (R12).

Upload titles start with the filename and are replaced by resolved bibliographic metadata. When
identifier lookup and model extraction cannot resolve the title, the PDF worker supplies the
printed first-page title when it can identify it from the layout, with PDF metadata as a fallback.
Ask accepts an optional model from the built-in OpenAI catalog for each request. The chosen model
goes through existing usage metering with built-in rates and local price overrides.

The notebook grounding tests use the workspace's `extract` document types, `ingest` chunker and embedding stage, and Tokio test runtime as development dependencies. This exercises the production indexing path with synthetic Markdown and an in-memory database.

**Target Platform**: Windows 11 primary (owner's machine); also builds on Linux/macOS. Desktop browsers (current Chromium, Firefox).

**Project Type**: Local web application (single binary: Axum server + Leptos SSR, serving a WASM client).

**Performance Goals**: paper ready ≤ 2 min (SC-001); answer starts streaming ≤ 5 s for 95% of questions (SC-005); search ≤ 2 s at 200 papers (SC-006); graph interactive ≤ 3 s at 100 papers (SC-004).

**Constraints**: reachable only from localhost (FR-030); no panics on untrusted input, PDF parsing isolated in a subprocess (FR-032); limits of 50 MB and 500 pages (FR-009); `cargo test` offline; monthly OpenAI spending limit (FR-033); no secrets in files or logs.

**Scale/Scope**: 1 user; ≤ 500 papers per topic, ≤ 2,000 papers total (~70k passages, ~140 MB of vectors); 9 UI routes; ~35 server functions.

## Constitution Check (pre-research)

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Status | Evidence |
|---|---|---|
| I. Rust Only | ✅ with 2 justified native deps | All app code, UI (Leptos/WASM), layout, dev automation (`xtask`) in Rust. No JS/TS/Python. Native: SQLite (C), `ring` (C/asm). See Complexity Tracking |
| II. Grounded, Cited Answers | ✅ | Marker grammar + validation against the retrieved set + pre-model relevance gate ([contracts/answer-format.md](./contracts/answer-format.md)); citation snapshots survive deletion |
| III. Untrusted Sources, Robust Ingestion | ✅ | Subprocess PDF extraction with timeout and limits; streaming size cap + magic check; generated file names; **SSRF guard on open-access PDF downloads** (OpenAlex returns arbitrary hosts: https only, block private/loopback/link-local IPs after DNS and after every redirect, ≤ 5 redirects, 50 MB cap, PDF magic check, R6). User input is only ever parsed into identifiers, never fetched as a URL; source text delimited and escaped; no model tools; HTML-escaped rendering; `forbid(unsafe_code)` |
| IV. Test-Backed Changes | ✅ | Every story has fixture-based tests; stubs for model and scholarly sources; `grounding-eval` convention adopted |
| V. Modular Workspace, Simplicity First | ✅ | 10 crates with single responsibilities and an acyclic dependency graph (below); no external queue, vector DB or search server; brute-force vectors justified by scale |
| Tech constraints | ✅ | Edition 2024, pinned toolchain, `Cargo.lock` committed, secrets from env only, deps listed above with reasons |
| Workflow & gates | ✅ | `cargo xtask check` = fmt + clippy `-D warnings` + tests; `rust-quality-gate` skill |

## Project Structure

### Documentation (this feature)

```text
specs/001-paper-notebook-graph/
├── plan.md              # This file
├── research.md          # Phase 0: decisions R1–R13
├── data-model.md        # Phase 1: entities, state machines, validation
├── quickstart.md        # Phase 1: run + validation scenarios V1–V6
├── contracts/
│   ├── http-api.md      # server functions, routes, AnswerEvent stream, errors
│   ├── answer-format.md # grounded answer grammar + validation (Principle II)
│   ├── config.md        # paper-graph.toml + env secrets
│   └── ui-routes.md     # pages and cross-cutting UI rules
├── checklists/requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks — not created here)
```

### Source Code (repository root)

```text
Cargo.toml                 # [workspace], [workspace.dependencies], [workspace.lints], leptos metadata
rust-toolchain.toml
.cargo/config.toml         # aliases (xtask), LIBSQLITE3_FLAGS if FTS5 needs enabling
crates/
├── domain/                # IDs (newtypes), entities, enums/state machines, AppError, shared DTOs. No I/O.
├── store/                 # SQLite: migrations/*.sql, repositories, FTS5 sync, embedding BLOB codec
├── extract/               # PDF → pages/blocks/sections/reference-section; the `extract` subprocess entry + limits
├── scholar/               # identifier parsing (DOI/arXiv), arXiv/OpenAlex/Crossref clients, cache, rate limits
├── llm/                   # LanguageModel + Embedder traits, OpenAI impl, stubs, usage metering, budget guard
├── search/                # chunk retrieval: FTS5 BM25 + cosine + RRF, filters, relevance gate
├── graph/                 # reference matching, cites/similar edges, overrides merge, force layout
├── ingest/                # job runner + pipeline stages (extract→metadata→chunk→embed→references→connect)
├── notebook/              # Q&A, summaries, comparisons, overviews, notes; prompt building; answer validation
└── web/                   # Leptos app (pages, components, server fns) + main.rs (Axum, guard, upload/files routes, `extract` subcommand)
xtask/                     # cargo xtask check | fixtures
fixtures/
├── grounding/<set>/{sources/, cases.toml}
├── graph/<set>/{papers/, expected.toml}
├── pdf/                   # good, malformed, encrypted, no-text, synthetic oversized (generated by xtask)
└── scholar/               # recorded arXiv/OpenAlex/Crossref responses
crates/*/tests/            # per-crate integration tests; web/tests/ for HTTP + server-fn tests
```

**Crate dependency graph (acyclic; domain crates never depend on `web`)**:

```text
domain ◄── store, extract, scholar, llm
search   ──► domain, store, llm(Embedder)
graph    ──► domain, store
ingest   ──► domain, store, extract, scholar, llm, graph
notebook ──► domain, store, search, llm
web      ──► all of the above
```

**Structure Decision**: a single Cargo workspace with 10 crates under `crates/` plus `xtask`.
Each crate is one responsibility (Principle V) and can be tested on its own. The splits that
matter most: `extract` is isolated because it handles hostile bytes and runs out-of-process;
`search` stands apart from `notebook` because US4 must work without the model; `graph`
stands apart because citation matching and layout are pure logic with their own fixtures.
`web` is the only crate that knows about HTTP or Leptos.

**Mapping to user stories**: US1 → domain, store, extract, scholar, ingest, web(library) ·
US2 → search, llm, notebook, web(ask) · US3 → graph, web(graph) · US4 → search, web(search) ·
US5 → notebook, web(notes).

## Constitution Check (post-design re-evaluation)

| Principle | Status | Design evidence |
|---|---|---|
| I | ✅ | No new native deps introduced in Phase 1. UI graph rendering is Leptos SVG; layout is in Rust (R8) |
| II | ✅ | Validation steps defined (answer-format §3); comparison cells use the same rules (§5); `Citation` snapshots (data-model) |
| III | ✅ | Upload streaming cap and magic check; subprocess limits (R4); generated `stored_name`; Host/Origin guard (R2); SSRF-guarded OA downloader (R6); secrets never returned (`get_settings` booleans) |
| IV | ✅ | Each story maps to fixtures in quickstart "Automated checks"; stubs defined (R12) |
| V | ✅ | Dependency graph acyclic; no service beyond the single binary; lazy similarity descriptions avoid needless calls |

**Result: PASS.** Two native dependencies are justified below. No unresolved NEEDS CLARIFICATION.

### Workspace usability refinement

Use shared graphite and gray tokens, keep the serif headings for topic names and papers, and use
ruled rows for the topic index. Put paper intake above the collection in a native disclosure that
starts open for an empty topic. Put the Ask composer before conversation history in reading order,
with history alongside the conversation on desktop. Check populated and empty topics, keyboard
focus, and wrapping at desktop and narrow browser widths.

The changes use the existing Leptos components and stylesheet (I and V). They preserve the
current ingestion, retrieval, and citation contracts (II and III). SSR integration tests cover
the intake and Ask layout in addition to browser checks of the rendered flows (IV).

### Research workflow follow-up

Use a native citation dialog with the original answer context and the stored passage.
Give each inline marker the same accessible source label as its listed citation.
Render extracted pages in the embedded paper view and link to the full paper separately.
Browser history holds the Search snapshot for its current entry, so Back can restore
results without issuing another search. Ask saves the active conversation, unsent questions,
and new-conversation source selection in browser session storage by topic. Restore the
selection after hydration. Keep the selected draft editable if its conversation cannot
load, and require the conversation to load before sending.
On narrow screens, place a native Conversations disclosure before the Ask thread.
Share the history data and selection actions with the desktop sidebar. After a successful
selection, close the disclosure and move focus to the thread or new question.
Use the existing paid-feature status to block Ask submissions when the OpenAI key
is missing. Keep drafts editable and put the explanation next to the submit action,
with links to the topic's keyword search mode and local setup instructions.
Route encrypted-PDF recovery through the existing topic uploader. Verify the citation
flow using synthetic offline conversations with live and removed passages.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|---|---|---|
| **Native dep: SQLite (C) via `libsqlite3-sys` bundled** (Principle I) | Relational queries, transactions across papers/passages/index, and FTS5 keyword search in one embedded file | Turso (pure-Rust SQLite) self-describes as not production-ready; redb + tantivy (pure Rust) means hand-writing relational queries and migrations, much more code for one user (R3). Revisit Turso later: a drop-in switch |
| **Native dep: `ring` crypto (C/asm) for TLS** (Principle I) | HTTPS to OpenAI, OpenAlex, Crossref, arXiv | No production-ready pure-Rust crypto provider for rustls; `aws-lc-rs` (the default) is also C and harder to build on Windows; OS TLS (`native-tls`) means OpenSSL on Linux (R5) |
| **Child process for PDF extraction** (Principle V: new worker) | Contains panics, stack overflows and memory blow-ups from hostile PDFs (FR-032, SC-008) | In-process `catch_unwind` cannot catch stack-overflow aborts or bound memory (R4) |
| **In-process background job runner** (Principle V: new worker) | Ingestion takes up to 2 min per paper and must survive restarts (edge case) | Processing inside the request would block the UI and lose work on restart; an external queue is overkill for one user (R10) |
