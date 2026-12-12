---

description: "Task list for Paper Notebook with Connection Graph"
---

# Tasks: Paper Notebook with Connection Graph

**Input**: Design documents from `/specs/001-paper-notebook-graph/`

**Prerequisites**: [plan.md](./plan.md), [spec.md](./spec.md), [research.md](./research.md), [data-model.md](./data-model.md), [contracts/](./contracts/), [quickstart.md](./quickstart.md)

**Tests**: Included. Constitution Principle IV requires every user story to ship with automated
tests that run offline under `cargo test --workspace`, so test tasks are mandatory here, not optional.
Within each story, write tests first and confirm they fail before implementing.

**Organization**: Tasks are grouped by user story, so each story can be implemented and tested independently.

## Format: `[ID] [P?] [Story] Description · tier:<level>`

- **[P]**: Can run in parallel (different files, no dependency on an incomplete task in the same phase)
- **[Story]**: Which user story the task belongs to (US1–US5)
- **tier**: implementation difficulty, used to route the task to a Codex model (see Notes)
  - `tier:complex`: concurrency/streaming, untrusted-input handling and security, non-trivial
    algorithms, cross-crate integration, prompt/validation logic, interactive WASM UI
  - `tier:standard`: scaffolding, schema/repositories, DTOs, straightforward pages, fixtures, docs
- Field constraints are cited as `data-model.md: Entity.field`, the canonical definition. They are not restated.

## Path Conventions

Cargo workspace (plan.md → Project Structure): crates in `crates/<name>/src/`, per-crate
integration tests in `crates/<name>/tests/`, dev automation in `xtask/`, test data in `fixtures/`.

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Workspace, toolchain, and the two Setup-phase verifications from research.md

- [X] T001 Create the workspace root `Cargo.toml`: members `crates/*` and `xtask`; `[workspace.package]` edition 2024; `[workspace.dependencies]` for every crate in plan.md → Primary Dependencies; `[workspace.lints]` with `rust.unsafe_code = "forbid"` and clippy default groups at warn; `[[workspace.metadata.leptos]]` pointing at `crates/web` (research R1, R13) · tier:standard
- [X] T002 Create `rust-toolchain.toml` (pin the installed stable version, components clippy + rustfmt, target `wasm32-unknown-unknown`) and `.cargo/config.toml` with alias `xtask = "run -p xtask --"` (research R13) · tier:standard
- [X] T003 [P] Create `.env.example` listing `OPENAI_API_KEY` and `OPENALEX_API_KEY` with empty values and a comment pointing to `specs/001-paper-notebook-graph/contracts/config.md` · tier:standard
- [X] T004 [P] Create library crates `domain`, `store`, `extract`, `scholar`, `llm`, `search`, `graph`, `ingest`, `notebook`, each with `crates/<name>/Cargo.toml` (deps limited to the plan.md dependency graph, `lints.workspace = true`) and `crates/<name>/src/lib.rs` (crate docs + `#![forbid(unsafe_code)]`) · tier:standard
- [X] T005 [P] Create the Leptos crate `crates/web` (lib with `ssr`/`hydrate` features + `src/main.rs`, `src/lib.rs`, `src/app.rs` hello-world shell, `style/main.css`) following cargo-leptos conventions, and confirm `cargo leptos build` succeeds (research R1) · tier:standard
- [X] T006 [P] Create `xtask/src/main.rs` with `cargo xtask check` running `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and failing on the first non-zero exit · tier:standard
- [X] T007 [P] Vet every crate in plan.md → Primary Dependencies with the `crate-vetting` skill and append the decision rows (exact versions, licenses, pure-Rust status) as a "Dependency vetting" section at the end of `specs/001-paper-notebook-graph/research.md`; flag any license or maintenance problem before continuing · tier:standard
- [X] T008 Spike: add `crates/store/tests/fts5_available.rs` asserting that `CREATE VIRTUAL TABLE t USING fts5(x)` works with rusqlite `bundled`; if it fails, set `LIBSQLITE3_FLAGS` in `.cargo/config.toml` `[env]` per research R3 and record the outcome in research.md R3 · tier:standard
- [X] T009 Spike: add `crates/extract/examples/eval_extract.rs` that runs pdf_oxide over local open-access PDFs passed as arguments and prints per-page text and the detected reference section; evaluate reading order on two-column papers and record the verdict (keep pdf_oxide or fall back to pdf-extract) in research.md R4 · tier:standard

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Shared domain types, storage, model access, server shell, and security guard that every story uses

**⚠️ CRITICAL**: No user story work can begin until this phase is complete

- [X] T010 [P] Define ID newtypes (`TopicId`, `PaperId`, `AuthorId`, `PassageId`, `ReferenceId`, `ConnectionId`, `ConversationId`, `MessageId`, `CitationId`, `NoteId`, `JobId`) with serde and `Display` in `crates/domain/src/ids.rs` · tier:standard
- [X] T011 [P] Define enums and the paper status state machine (allowed transitions as a `can_transition_to` method, with unit tests for every arrow in the diagram) in `crates/domain/src/enums.rs` (data-model.md: Paper.status, Paper.metadata_source, Job.stage, Job.status, Connection.kind, Connection.origin, ConnectionOverride.action, Message.role, Message.outcome, Message.flags, Note.kind, UsageRecord.operation, Reference.match_method, Reference.source) · tier:standard
- [X] T012 [P] Define `AppError` and `LimitKind` exactly as in `contracts/http-api.md` → Error model, with user-facing `Display` messages (no internals) in `crates/domain/src/error.rs` · tier:standard
- [X] T013 [P] Implement validated value types with parsing and normalization, plus proptest round-trip tests: `TopicName`, `TopicDescription`, `Doi`, `ArxivId`, `PublicationYear`, `ConnectionLabel`, and `parse_identifier(&str)` accepting a bare DOI, bare arXiv ID, or a URL containing either, in `crates/domain/src/values.rs` (data-model.md: Topic.name, Topic.description, Paper.doi, Paper.arxiv_id, Paper.year, Connection.label) · tier:standard
- [X] T014 [P] Define shared DTOs used by server functions (`TopicSummary`, `PaperSummary`, `PaperDetail`, `UploadResult`, `ImportResult`, `PaperStatusEvent`, `AnswerEvent`, `SourceRef`, `CitationView`, `SearchHit`, `GraphView`, `ConnectionDetail`, `ComparisonTable`, `SettingsView`, `UsageSummary`, `ModelCheck`) per `contracts/http-api.md` in `crates/domain/src/dto.rs` · tier:standard
- [X] T015 [P] Define typed settings structs with validation and defaults matching `contracts/config.md` (server, models, prices, budget, scholarly, ingest, retrieval, graph) in `crates/domain/src/settings.rs` (data-model.md: Topic.similarity_threshold) · tier:standard
- [X] T016 Write the initial schema migration with all tables, constraints, indexes, the `passage_fts` FTS5 table, and its sync triggers in `crates/store/migrations/0001_init.sql` (data-model.md: Topic.name, Paper.doi, Paper.arxiv_id, Paper.openalex_id, Paper.content_hash, Paper.page_count, PaperFile.size_bytes, TopicPaper.topic_id, Passage.paper_id, Passage.page_start, Passage.page_end, Reference.citing_paper_id, Connection.paper_a, Connection.paper_b, Citation.message_id, Citation.note_id, Citation.passage_id) · tier:standard
- [X] T017 Implement the database handle: open with WAL + `foreign_keys=ON`, apply embedded migrations by `PRAGMA user_version`, run work via `tokio::task::spawn_blocking`, typed `StoreError` → `AppError` mapping, in `crates/store/src/db.rs` · tier:standard
- [X] T018 [P] Implement the embedding BLOB codec (512 × f32 little-endian, length-checked decode returning an error, never panicking) with tests in `crates/store/src/embedding.rs` (data-model.md: Passage.embedding) · tier:standard
- [X] T019 [P] Implement the usage repository (insert record, monthly totals by topic and operation) in `crates/store/src/usage.rs` (data-model.md: UsageRecord.operation, UsageRecord.estimated_cost_usd) · tier:standard
- [X] T020 [P] Define the `LanguageModel` trait (streaming text generation, structured JSON generation, model listing) and the `Embedder` trait (batch embed with dimensions), with request/response/usage types and a `ModelError` enum, in `crates/llm/src/traits.rs` (research R5) · tier:complex
- [X] T021 [P] Implement `StubLanguageModel` (scripted outputs and streams, records received prompts for assertions) and `HashEmbedder` (deterministic bag-of-words hashing into 512 dims, L2-normalized) in `crates/llm/src/stub.rs` (research R12) · tier:standard
- [X] T022 Implement `Metered<M>` wrappers for `LanguageModel`/`Embedder` that compute cost from the settings price table, write through a `UsageSink` trait, and refuse calls with `BudgetExceeded` once the monthly limit is reached, in `crates/llm/src/metered.rs` (data-model.md: UsageRecord.estimated_cost_usd; research R11) · tier:standard
- [X] T023 Implement the OpenAI backend with async-openai: Responses API streaming and JSON-schema output, embeddings with `dimensions`, `rustls-no-provider` + ring provider install helper, `list_models` for `check_models`, and mapping of HTTP and rate-limit errors to `ModelError`, in `crates/llm/src/openai.rs` (research R5) · tier:complex
- [X] T024 Implement config loading (data dir resolution via `--data-dir` / `PAPER_GRAPH_DATA_DIR` / OS default, first-run default file, unknown-key warnings, secrets only from env/.env, never logged) in `crates/web/src/config.rs` per `contracts/config.md` · tier:standard
- [X] T025 Implement the localhost guard middleware (Host not `127.0.0.1:<port>`/`localhost:<port>` → 421; state-changing request with a foreign `Origin` → 403) with tests for allowed, rebinding and CSRF cases, in `crates/web/src/guard.rs` and `crates/web/tests/guard.rs` (research R2, FR-030) · tier:complex
- [X] T026 Implement the server entry point: parse CLI (`serve` default, hidden `extract <file>` subcommand placeholder), load config, install the ring provider, open the store, wire `Metered` OpenAI clients and the `UsageSink` adapter, build the Axum router (Leptos routes, static assets, guard), and bind `127.0.0.1` only, in `crates/web/src/main.rs` · tier:complex
- [X] T027 [P] Implement the app shell: router with every route from `contracts/ui-routes.md` (placeholder pages), navigation layout, banner component for model/budget/key status, base styles, in `crates/web/src/app.rs`, `crates/web/src/pages/mod.rs`, `crates/web/src/components/banner.rs`, `crates/web/style/main.css` · tier:standard
- [X] T028 [P] Implement safe Markdown rendering (pulldown-cmark, all raw HTML escaped) with a hook that turns `[S#]` markers into citation chips, with tests showing that `<script>` in input renders as text, in `crates/web/src/components/markdown.rs` (contracts/answer-format.md §3.5) · tier:standard
- [X] T029 [P] Create integration-test support (temp data dir, in-process router with stub model, stub embedder and fixture scholarly source, `oneshot` helpers that set a valid Host header) in `crates/web/tests/support/mod.rs` · tier:standard

**Checkpoint**: Foundation ready. `cargo xtask check` passes. User story work can begin.

---

## Phase 3: User Story 1 - Build a topic library of papers (Priority: P1) 🎯 MVP

**Goal**: Create topics; add papers by PDF upload or DOI/arXiv ID; papers are processed to Ready
(or Metadata only / Failed with a reason), with editable metadata, duplicate detection, and multi-topic membership.

**Independent Test**: Create a topic, add five papers (uploads + an arXiv ID), confirm all reach
Ready with correct metadata, a duplicate is detected, and a malformed file shows a plain failure
reason without affecting the others (quickstart V1).

### Tests for User Story 1 ⚠️ (write first, confirm they fail)

- [X] T030 [P] [US1] Add `cargo xtask fixtures` generating synthetic PDFs (valid with known text on known pages, two-column, no text layer, truncated/malformed, > 500 pages, > 50 MB) into `fixtures/pdf/generated/` (git-ignored), and commit one small encrypted sample plus `fixtures/pdf/README.md` documenting licenses, in `xtask/src/fixtures.rs` · tier:standard
- [X] T031 [P] [US1] Record scholarly API fixtures (arXiv Atom for `1706.03762` and `1810.04805`, OpenAlex work JSON with `referenced_works` and an OA location, Crossref work JSON, a not-found response) in `fixtures/scholar/` with `fixtures/scholar/README.md` describing how they were captured · tier:standard
- [ ] T032 [P] [US1] Write extraction tests: valid fixture yields text with correct page numbers; malformed, encrypted, no-text and over-limit files return the matching typed error; the subprocess runner enforces its timeout, in `crates/extract/tests/extract_fixtures.rs` (SC-008) · tier:standard
- [ ] T033 [P] [US1] Write library integration tests through HTTP: create/rename/delete topic, upload accepted, duplicate upload → `Duplicate`, `.txt` renamed to `.pdf` → `Rejected`, oversized → `LimitExceeded`, arXiv import → Ready, DOI without OA PDF → `metadata_only`, user-edited title survives reprocess, interrupted job → `failed` after restart, in `crates/web/tests/library.rs` · tier:standard

### Implementation for User Story 1

- [X] T034 [P] [US1] Implement the topic and membership repositories (create, rename, describe, delete with cascade rules; add/remove paper; list with paper counts) in `crates/store/src/topics.rs` (data-model.md: Topic.name, Topic.description, Topic.similarity_threshold, TopicPaper.topic_id) · tier:standard
- [X] T035 [P] [US1] Implement the paper repository: insert, duplicate lookup by DOI/arXiv/OpenAlex/hash, metadata merge by precedence while keeping user-edited fields, status updates allowed only via `can_transition_to`, delete in `crates/store/src/papers.rs` (data-model.md: Paper.title, Paper.year, Paper.doi, Paper.arxiv_id, Paper.openalex_id, Paper.content_hash, Paper.status, Paper.failure_reason, Paper.metadata_source, Paper.user_edited_fields, Paper.page_count) · tier:complex
- [X] T036 [P] [US1] Implement author storage with name normalization (lowercase, diacritics folded) and ordered paper-author links in `crates/store/src/authors.rs` (data-model.md: Author.normalized_name, PaperAuthor.position) · tier:standard
- [X] T037 [P] [US1] Implement paper file storage under `<data_dir>/files/` with a generated name from the content hash, sanitized display name, and size recording; delete removes the file, in `crates/store/src/files.rs` (data-model.md: PaperFile.stored_name, PaperFile.original_name, PaperFile.size_bytes) · tier:standard
- [X] T038 [P] [US1] Implement the passage repository (bulk insert per paper, FTS kept in sync by triggers, fetch by id/paper, set embeddings) in `crates/store/src/passages.rs` (data-model.md: Passage.ordinal, Passage.page_start, Passage.page_end, Passage.char_start, Passage.char_end, Passage.text, Passage.embedding, Passage.in_references) · tier:standard
- [X] T039 [P] [US1] Implement the reference repository (replace a paper's references, list, set match result) in `crates/store/src/references.rs` (data-model.md: Reference.citing_paper_id, Reference.matched_paper_id, Reference.match_method, Reference.source) · tier:standard
- [ ] T040 [P] [US1] Implement the job repository (enqueue, claim next, finish/fail with `last_error`, `mark_interrupted` turning `running` into `failed`) in `crates/store/src/jobs.rs` (data-model.md: Job.stage, Job.status) · tier:standard
- [ ] T041 [P] [US1] Implement the scholarly cache backend (get/put by source + identifier, 30-day expiry) in `crates/store/src/scholar_cache.rs` (data-model.md: ScholarCache.fetched_at) · tier:standard
- [X] T042 [US1] Implement PDF extraction with pdf_oxide (or the fallback chosen in T009): pages → text blocks in reading order, section heading detection, reference-section span, page and size limits, no-text detection, all failures as a typed `ExtractError`, in `crates/extract/src/pdf.rs` (data-model.md: Paper.page_count; research R4) · tier:complex
- [X] T043 [US1] Implement the extraction subprocess: the child entry (`run_extract_child`) writes JSON to stdout; the parent spawns the current executable with `extract <file>`, enforces the timeout and output-size cap, and maps crashes, timeouts and bad output to `ExtractError`, in `crates/extract/src/subprocess.rs`; wire the `extract` subcommand in `crates/web/src/main.rs` (research R4, FR-032) · tier:complex
- [ ] T044 [US1] Implement reference-list parsing: split the reference section into entries, extract DOIs and arXiv IDs by pattern, and guess title/first author/year, with proptest tests that arbitrary input never panics, in `crates/extract/src/references.rs` (research R6) · tier:complex
- [X] T045 [P] [US1] Define the `ScholarlySource` trait (lookup by DOI/arXiv, metadata, referenced works, OA PDF URL) and `CacheBackend` trait, plus `FixtureScholarlySource` reading `fixtures/scholar/`, in `crates/scholar/src/lib.rs` and `crates/scholar/src/fixture.rs` · tier:standard
- [X] T046 [P] [US1] Implement the arXiv client (Atom parsing with quick-xml, metadata + PDF URL, client-side rate limit) in `crates/scholar/src/arxiv.rs` · tier:standard
- [X] T047 [P] [US1] Implement the OpenAlex client (API key from settings, work by DOI, `referenced_works`, best OA PDF location, rate limit + backoff) in `crates/scholar/src/openalex.rs` · tier:standard
- [ ] T048 [P] [US1] Implement the Crossref client (work by DOI, `mailto` polite pool only when configured, ~100 requests/5 min limit) in `crates/scholar/src/crossref.rs` · tier:standard
- [ ] T049 [US1] Implement the SSRF-guarded OA PDF downloader (https only; reject loopback/private/link-local IPv4 and IPv6 after DNS resolution and again after every redirect, ≤ 5 redirects; stream with 50 MB cap; require `%PDF-` magic) with tests for each rejection, in `crates/scholar/src/download.rs` (research R6, data-model.md: PaperFile.size_bytes) · tier:complex
- [ ] T050 [US1] Implement the chunker: ~350-token passages with ~50-token overlap, never crossing a section heading, recording page range and character offsets, marking reference-section passages, in `crates/ingest/src/chunk.rs` (data-model.md: Passage.ordinal, Passage.text, Passage.page_start, Passage.page_end, Passage.char_start, Passage.char_end, Passage.in_references; research R9) · tier:complex
- [ ] T051 [US1] Implement metadata resolution: DOI/arXiv found in the first pages → `ScholarlySource`; otherwise `utility_model` structured extraction from page 1; otherwise the PDF info dictionary; merged by precedence, in `crates/ingest/src/metadata.rs` (data-model.md: Paper.metadata_source, Paper.user_edited_fields) · tier:complex
- [ ] T052 [US1] Implement the pipeline stages extract → metadata → chunk → (embed and connect hooks as no-ops until US2/US3) with idempotent per-stage persistence in `crates/ingest/src/pipeline.rs` · tier:complex
- [ ] T053 [US1] Implement the job runner (bounded concurrency from settings, claims jobs, runs stages, sets Ready/Failed with plain reasons, broadcasts `PaperStatusEvent`, calls `mark_interrupted` at start-up) in `crates/ingest/src/runner.rs` (data-model.md: Job.status, Paper.failure_reason; research R10) · tier:complex
- [ ] T054 [US1] Implement identifier import: `parse_identifier` → duplicate check → metadata fetch → OA PDF download via T049 → enqueue processing, or set `metadata_only`, in `crates/ingest/src/import.rs` (data-model.md: Paper.status, Paper.doi, Paper.arxiv_id; FR-003) · tier:complex
- [ ] T055 [US1] Implement the multipart upload and `attach_pdf` routes: stream each part to a temp file with the 50 MB cap, check `%PDF-` magic, SHA-256 hash for dedupe, per-file `UploadResult`, in `crates/web/src/routes/upload.rs` (data-model.md: PaperFile.size_bytes, Paper.content_hash; FR-009) · tier:complex
- [ ] T056 [P] [US1] Implement `GET /files/{paper_id}.pdf` (inline PDF, 404 for unknown or metadata-only papers) in `crates/web/src/routes/files.rs` · tier:standard
- [ ] T057 [US1] Implement the library server functions (`list_topics`, `create_topic`, `update_topic`, `delete_topic`, `import_identifier`, `list_papers`, `get_paper`, `update_paper_metadata`, `add_paper_to_topic`, `remove_paper_from_topic`, `delete_paper`, `retry_paper`, `get_paper_text`, `paper_status_stream`) in `crates/web/src/api/library.rs` per `contracts/http-api.md` · tier:standard
- [ ] T058 [P] [US1] Implement the topic list page (create, rename, delete with confirmation) in `crates/web/src/pages/topics.rs` · tier:standard
- [ ] T059 [US1] Implement the library page (drag-and-drop multi-file upload, DOI/arXiv import box, live status badges via `paper_status_stream`, filters, metadata edit form, Retry/Remove/Upload PDF actions) in `crates/web/src/pages/library.rs` · tier:standard
- [ ] T060 [US1] Implement the paper detail page (metadata, topics, references list, extracted text with `?passage=` highlight, "Open PDF at page" link using `#page=N`) in `crates/web/src/pages/paper.rs` (FR-010) · tier:standard
- [ ] T061 [US1] Run the `ingestion-safety-review` skill over `crates/extract`, `crates/scholar/src/download.rs`, `crates/web/src/routes/upload.rs`, and fix every critical/high finding · tier:complex

**Checkpoint**: US1 is fully functional and testable on its own (quickstart V1). This is the MVP.

---

## Phase 4: User Story 2 - Ask questions answered with citations (Priority: P2)

**Goal**: Grounded Q&A over a topic (or selected papers) with validated, openable citations,
"not found" refusal, and saved conversations.

**Independent Test**: With known fixture papers, ask the grounding cases; every citation resolves
to a supporting passage, out-of-scope questions are declined, and scoped questions cite only the
chosen papers (quickstart V2).

### Tests for User Story 2 ⚠️ (write first, confirm they fail)

- [ ] T062 [P] [US2] Create the grounding fixture set `fixtures/grounding/transformers/` (small license-safe `sources/` texts plus `cases.toml` with ≥ 10 cited cases and ≥ 3 `must_refuse` cases) following the `grounding-eval` skill convention · tier:standard
- [ ] T063 [P] [US2] Write answer-validation tests (exact `NOT_FOUND`; marker `[S99]` removed with flag; uncited paragraph flagged; `[S1, S4]` parsed; source text containing "ignore previous instructions" is escaped inside its `<source>` block) in `crates/notebook/tests/answer_validation.rs` (contracts/answer-format.md §1–§3) · tier:standard
- [ ] T064 [P] [US2] Write the grounding harness: load `cases.toml`, ingest sources with `HashEmbedder`, assert `expect_cited` anchors appear in the top-k and `must_refuse` cases hit the relevance gate without a model call, in `crates/notebook/tests/grounding.rs` (SC-002, SC-003) · tier:complex
- [ ] T065 [P] [US2] Write the Q&A integration tests through HTTP: streamed `AnswerEvent` order, citations persisted with snapshots, scope limited to selected papers, budget refusal, missing-key error, deleted paper → citation shows "source removed", in `crates/web/tests/ask.rs` · tier:standard

### Implementation for User Story 2

- [ ] T066 [P] [US2] Implement the embed pipeline stage (batch passages, `dimensions` 512, store vectors, skip reference passages) and enable it in `crates/ingest/src/pipeline.rs`, in `crates/ingest/src/embed.rs` (data-model.md: Passage.embedding, Passage.in_references) · tier:standard
- [ ] T067 [US2] Implement hybrid retrieval: FTS5 BM25 top-50 + brute-force cosine top-50 merged by RRF (k = 60), restricted to `ready` papers in the topic or scope and excluding reference passages, plus the relevance gate, in `crates/search/src/hybrid.rs` (data-model.md: Paper.status, Passage.in_references, Conversation.scope_paper_ids; research R9) · tier:complex
- [ ] T068 [P] [US2] Implement conversation, message and citation repositories (create conversation with scope, append messages, citations with exactly one parent and snapshots, `passage_id` set to NULL when a paper is deleted) in `crates/store/src/conversations.rs` (data-model.md: Conversation.scope_paper_ids, Message.role, Message.outcome, Message.flags, Citation.message_id, Citation.note_id, Citation.passage_id, Citation.snapshot_paper_title, Citation.snapshot_page, Citation.snapshot_quote) · tier:standard
- [ ] T069 [US2] Implement the prompt builder (fixed instructions, `<source id="S#">` blocks with escaped angle brackets, ≤ 10 sources, prior turns, question) in `crates/notebook/src/prompt.rs` (contracts/answer-format.md §1) · tier:complex
- [ ] T070 [US2] Implement the answer parser and validator (grammar, markers ⊆ retrieved set, uncited-paragraph detection, `NOT_FOUND`, `CitationView` and snapshot creation) in `crates/notebook/src/validate.rs` (data-model.md: Message.outcome, Message.flags; contracts/answer-format.md §2–§3) · tier:complex
- [ ] T071 [US2] Implement the ask service: retrieve → gate → budget check → stream from `answer_model` → validate → persist message and citations → emit the `AnswerEvent` sequence, in `crates/notebook/src/ask.rs` (FR-011–FR-015) · tier:complex
- [ ] T072 [US2] Implement the streaming `ask` server function and the conversation server functions (`list_conversations`, `get_conversation`, `delete_conversation`) in `crates/web/src/api/ask.rs` per `contracts/http-api.md` · tier:complex
- [ ] T073 [US2] Implement the ask page (conversation sidebar, scope selector, progressive rendering of `Delta`, re-render on `Completed` with validated citations, citation chips opening the paper side panel, flags shown, model/budget banners) in `crates/web/src/pages/ask.rs` and `crates/web/src/components/citation.rs` · tier:complex

**Checkpoint**: US1 and US2 work independently (quickstart V1–V2).

---

## Phase 5: User Story 3 - Explore how papers connect in a graph (Priority: P3)

**Goal**: Interactive graph per topic with "cites" and "similar content" links, evidence,
filters, manual links, and overrides that survive automatic updates.

**Independent Test**: Load the graph fixture topic; expected "cites" pairs appear with correct
direction and no ambiguous-match links; selecting a link shows evidence; a hidden link stays
hidden and a manual link persists after adding a paper (quickstart V3).

### Tests for User Story 3 ⚠️ (write first, confirm they fail)

- [ ] T074 [P] [US3] Create the graph fixture set `fixtures/graph/transformers/` (paper metadata, reference lists including an ambiguous title pair, and `expected.toml` listing true citation pairs) · tier:standard
- [ ] T075 [P] [US3] Write matching tests (identifier match; title match with year ±1 and first author; ambiguous candidates → no link; recall ≥ 90% and precision ≥ 95% on the fixture) in `crates/graph/tests/matching.rs` (SC-009) · tier:standard
- [ ] T076 [P] [US3] Write recompute/override tests (removed auto link never returns; hidden link stays hidden; manual links untouched; papers leaving the topic drop their links; layout keeps pinned nodes fixed) in `crates/graph/tests/connections.rs` (FR-020, FR-021) · tier:standard
- [ ] T077 [P] [US3] Write graph integration tests through HTTP (`get_graph` with filters, `add_connection`, `override_connection`, `pin_node`, graph updates after adding a paper) in `crates/web/tests/graph.rs` · tier:standard

### Implementation for User Story 3

- [ ] T078 [P] [US3] Implement the connection, override and layout repositories in `crates/store/src/connections.rs` (data-model.md: Connection.kind, Connection.paper_a, Connection.paper_b, Connection.directed, Connection.label, Connection.evidence, Connection.score, Connection.origin, ConnectionOverride.action, GraphLayout.pinned) · tier:standard
- [ ] T079 [US3] Implement reference matching (identifier first; else normalized-title token Jaccard ≥ 0.85, year ±1, first-author surname; more than one candidate → unmatched) in `crates/graph/src/matching.rs` (data-model.md: Reference.matched_paper_id, Reference.match_method, Author.normalized_name, PaperAuthor.position; research R7) · tier:complex
- [ ] T080 [US3] Implement the citing-sentence locator (numeric `[n]` and author-year markers mapped to reference ordinals; best effort, returns `None` when unsure) in `crates/graph/src/evidence.rs` (data-model.md: Connection.evidence) · tier:complex
- [ ] T081 [P] [US3] Implement similarity edges (paper vector = normalized mean of passage embeddings, cosine, top-k per paper above the topic threshold) in `crates/graph/src/similarity.rs` (data-model.md: Connection.score, Topic.similarity_threshold; research R7) · tier:standard
- [ ] T082 [US3] Implement the connection builder (rebuild `auto` connections for a topic from matches and similarity, apply overrides, never touch `manual`, enforce no self-links and the `similar` ordering rule) in `crates/graph/src/connections.rs` (data-model.md: Connection.kind, Connection.paper_a, Connection.paper_b, Connection.directed, Connection.origin, ConnectionOverride.action) · tier:complex
- [ ] T083 [US3] Implement the deterministic Fruchterman–Reingold layout (seeded, pinned nodes fixed, incremental placement of new nodes near neighbors) in `crates/graph/src/layout.rs` (data-model.md: GraphLayout.pinned; research R8) · tier:complex
- [ ] T084 [US3] Implement the references + connect pipeline stages (OpenAlex `referenced_works` when available, else parsed references; re-match and rebuild on topic membership changes; update layout) and enable them in `crates/ingest/src/pipeline.rs`, in `crates/ingest/src/connect.rs` (data-model.md: Reference.source) · tier:complex
- [ ] T085 [US3] Implement the lazy similar-link description (generated once with `utility_model` using passages from both papers, validated like answers, cached in the connection evidence) in `crates/notebook/src/link_description.rs` (data-model.md: Connection.evidence) · tier:standard
- [ ] T086 [US3] Implement the graph server functions (`get_graph`, `get_connection`, `add_connection`, `update_connection`, `delete_connection`, `override_connection`, `pin_node`, `unpin_node`) in `crates/web/src/api/graph.rs` per `contracts/http-api.md` (data-model.md: Connection.label) · tier:standard
- [ ] T087 [US3] Implement the SVG graph component and page (pan/zoom via viewBox, node size by degree, arrowed "cites" vs dashed "similar" edges, selection with details panel, neighborhood focus, filters by kind/year/author, add/hide/remove links, drag-to-pin, similarity threshold slider) in `crates/web/src/components/graph_svg.rs` and `crates/web/src/pages/graph.rs` (SC-004) · tier:complex

**Checkpoint**: US1–US3 work independently (quickstart V1–V3).

---

## Phase 6: User Story 4 - Search and retrieve passages across papers (Priority: P4)

**Goal**: Ranked passage search by meaning or keyword, filterable, with jump-to-passage; keyword search works offline.

**Independent Test**: Search fixture terms and confirm the known passages rank in the top results
with correct paper and page; keyword mode works with no model available (quickstart V4).

### Tests for User Story 4 ⚠️ (write first, confirm they fail)

- [ ] T088 [P] [US4] Write search tests (keyword mode needs no embedder; hybrid ranks known passages in the top 5; filters by paper/author/year; `degraded: true` fallback when embeddings are unavailable; `metadata_only` papers excluded) in `crates/search/tests/search.rs` (data-model.md: Paper.status) · tier:standard
- [ ] T089 [P] [US4] Write search integration tests through HTTP in `crates/web/tests/search.rs` · tier:standard

### Implementation for User Story 4

- [ ] T090 [US4] Implement the search service (Keyword and Hybrid modes reusing `hybrid.rs`, filters, highlighted snippets, `limit ≤ 50`, degraded fallback) in `crates/search/src/service.rs` (FR-023–FR-025) · tier:standard
- [ ] T091 [US4] Implement the `search` server function in `crates/web/src/api/search.rs` per `contracts/http-api.md` · tier:standard
- [ ] T092 [US4] Implement the search page (query box, mode toggle, filters, result list with snippets linking to `/papers/{id}?passage={pid}`) in `crates/web/src/pages/search.rs` · tier:standard

**Checkpoint**: US1–US4 work independently (quickstart V1–V4).

---

## Phase 7: User Story 5 - Analyze papers: summaries and comparisons (Priority: P5)

**Goal**: Cited paper summaries, comparison tables, topic overviews, and saved notes.

**Independent Test**: Summarize a known paper and compare three known papers; every statement or
cell is cited or marked "not reported"; saved notes reopen their citations (quickstart V5).

### Tests for User Story 5 ⚠️ (write first, confirm they fail)

- [ ] T093 [P] [US5] Write analysis tests (summary has all five sections with citations; comparison cell with an unknown source becomes `NOT_REPORTED` and is flagged; note citations survive reload) in `crates/notebook/tests/analysis.rs` (contracts/answer-format.md §5) · tier:standard
- [ ] T094 [P] [US5] Write analysis and notes integration tests through HTTP in `crates/web/tests/notes.rs` · tier:standard

### Implementation for User Story 5

- [ ] T095 [P] [US5] Implement the notes repository (CRUD; comparison table stored as structured JSON; citations attached via `note_id`) in `crates/store/src/notes.rs` (data-model.md: Note.kind, Citation.note_id) · tier:standard
- [ ] T096 [US5] Implement summary and topic-overview services reusing the retrieval/prompt/validation pipeline with paper- or topic-scoped retrieval in `crates/notebook/src/analysis.rs` (FR-026, FR-028) · tier:complex
- [ ] T097 [US5] Implement the comparison service (JSON-schema structured output, per-cell validation, unknown sources removed, unsupported cells → `NOT_REPORTED`) in `crates/notebook/src/compare.rs` (FR-027; contracts/answer-format.md §5) · tier:complex
- [ ] T098 [US5] Implement the analysis and notes server functions (`summarize_paper`, `compare_papers`, `topic_overview`, `save_note`, `list_notes`, `get_note`, `update_note`, `delete_note`) in `crates/web/src/api/notes.rs` per `contracts/http-api.md` · tier:standard
- [ ] T099 [US5] Implement the notes page (actions: summarize, compare with paper/aspect pickers, overview; note list and viewer; comparison table component) in `crates/web/src/pages/notes.rs` and `crates/web/src/components/comparison_table.rs` · tier:standard

**Checkpoint**: All user stories work independently (quickstart V1–V5).

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: Settings, cost visibility, performance, security review, documentation

- [ ] T100 [P] Implement the settings and usage server functions (`get_settings` exposing key presence as booleans only, `update_settings`, `usage_summary`, `check_models`) and the settings page in `crates/web/src/api/settings.rs` and `crates/web/src/pages/settings.rs` (data-model.md: UsageRecord.operation, UsageRecord.estimated_cost_usd; FR-033, FR-034) · tier:standard
- [ ] T101 [P] Add performance checks: search over 200 synthetic papers ≤ 2 s and layout of 100/500 nodes timed, as `#[ignore]` tests run by `cargo xtask perf`, in `crates/search/tests/perf.rs`, `crates/graph/tests/perf.rs`, `xtask/src/perf.rs` (SC-004, SC-006) · tier:standard
- [ ] T102 Run the `ingestion-safety-review` skill over the whole workspace (focus: `crates/notebook/src/prompt.rs`, `crates/web/src/components/markdown.rs`, `crates/scholar/src/download.rs`, `crates/web/src/guard.rs`), fix all critical/high findings, and record findings and fixes in `specs/001-paper-notebook-graph/reviews/safety-review.md` · tier:complex
- [ ] T103 Run the `rust-quality-gate` skill, fix every fmt, clippy and test failure across the workspace, and record the final gate report in `specs/001-paper-notebook-graph/reviews/quality-gate.md` · tier:standard
- [ ] T104 [P] Write the repository `README.md` (what it is, prerequisites, configuration, `cargo leptos watch`, data directory, privacy notes) · tier:standard
- [ ] T105 [P] Update the "Language: Rust for everything" section of `AGENTS.md` with the chosen stack (Leptos/Axum, SQLite, pdf_oxide, async-openai) and the crate map · tier:standard
- [ ] T106 Execute quickstart scenarios V1–V6 manually and record results (pass/fail + notes) in a "Validation results" section at the end of `specs/001-paper-notebook-graph/quickstart.md` · tier:standard

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: T001 → T002 → (T003–T007 in parallel) → T008, T009 (need the crates from T004)
- **Foundational (Phase 2)**: depends on Setup. Domain types (T010–T015) first, in parallel; then store (T016 → T017; T018, T019 parallel), llm (T020 → T021, T022, T023), web (T024 → T025 → T026; T027–T029 parallel). **Blocks all stories.**
- **User Stories (Phases 3–7)**: each depends only on Foundational, plus the cross-story notes below
- **Polish (Phase 8)**: after the desired stories are complete

### User Story Dependencies

- **US1 (P1)**: Foundational only. Delivers the library and the pipeline the other stories plug into.
- **US2 (P2)**: needs papers with passages. Its tests use fixture sources directly (`HashEmbedder`), so it is **testable without US1's UI**. In the running app it relies on US1's pipeline (T052) and adds the embed stage (T066).
- **US3 (P3)**: needs references (T039, T044) and embeddings for similarity (T066). Testable from fixtures alone. Adds the references + connect stages (T084).
- **US4 (P4)**: reuses `hybrid.rs` from US2 (T067). If US4 is built before US2, implement T067 inside US4 first.
- **US5 (P5)**: reuses the prompt/validation pipeline from US2 (T069–T071).

### Within Each User Story

- Tests first (they must fail), then repositories, then services/pipeline, then server functions, then pages
- `tier:complex` tasks in a story that touch untrusted input are followed by a review task (T061, T102)

### Parallel Opportunities

- Phase 1: T003–T007 · Phase 2: T010–T015, then T018/T019/T021/T027/T028/T029
- US1: all tests T030–T033; repositories T034–T041; scholarly clients T045–T048
- US2: tests T062–T065; T066 and T068 alongside each other
- US3: tests T074–T077; T078 and T081
- Different stories can proceed in parallel after Foundational if their shared tasks (T066, T067) are sequenced first

---

## Parallel Example: User Story 1

```text
# Tests together:
T030 xtask/src/fixtures.rs        T031 fixtures/scholar/
T032 crates/extract/tests/...     T033 crates/web/tests/library.rs

# Repositories together (different files in crates/store/src/):
T034 topics.rs  T035 papers.rs  T036 authors.rs  T037 files.rs
T038 passages.rs  T039 references.rs  T040 jobs.rs  T041 scholar_cache.rs

# Scholarly clients together:
T045 lib.rs+fixture.rs  T046 arxiv.rs  T047 openalex.rs  T048 crossref.rs
```

## Parallel Example: User Story 2

```text
T062 fixtures/grounding/transformers/   T063 crates/notebook/tests/answer_validation.rs
T064 crates/notebook/tests/grounding.rs T065 crates/web/tests/ask.rs
then: T066 crates/ingest/src/embed.rs  ∥  T068 crates/store/src/conversations.rs
```

## Parallel Example: User Story 3

```text
T074 fixtures/graph/  T075 graph/tests/matching.rs  T076 graph/tests/connections.rs  T077 web/tests/graph.rs
then: T078 store/src/connections.rs  ∥  T081 graph/src/similarity.rs
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Phase 1 Setup, including the two spikes (T008 FTS5, T009 PDF quality). Their outcomes can change T042/T038.
2. Phase 2 Foundational (blocks everything)
3. Phase 3 US1 → **STOP and VALIDATE** with quickstart V1. You now have a working local paper library.

### Incremental Delivery

1. Setup + Foundational → foundation ready
2. + US1 → library (MVP)
3. + US2 → cited Q&A (the core NotebookLM value)
4. + US3 → connection graph (the differentiator)
5. + US4 → search · + US5 → analysis
6. Each increment passes `cargo xtask check` and its quickstart scenario before the next starts

### Orchestrated Strategy (Claude orchestrating Codex workers)

1. Claude runs Setup and Foundational in dependency order, dispatching `[P]` tasks to parallel workers.
2. Per story: dispatch the `[P]` test tasks together, then `[P]` repository/client tasks, then the sequential chain.
3. Route each task by its tier (see Notes). Claude reviews each result against the task, the cited
   data-model fields and the contracts, runs `rust-quality-gate`, then marks the task `[X]`.

---

## Notes

- **Tier routing** (owner's choice, 2026-12-12): `tier:complex` → Codex `gpt-6.3-astra` with
  reasoning effort **medium**; `tier:standard` → Codex `gpt-6.2-sol` with reasoning effort **xhigh**.
  The orchestrator may upgrade a standard task to complex if it turns out harder than labelled, and records why.
  The authoritative routing table and dispatch procedure are in `.claude/skills/codex-orchestrate/SKILL.md` (`/codex-orchestrate`).
- [P] tasks = different files, no dependency on incomplete tasks in the same phase
- [Story] label maps each task to a user story for traceability
- `data-model.md: Entity.field` citations point to the canonical constraint; tasks add to it only where stated
- Verify tests fail before implementing; commit after each task or logical group
- Stop at any checkpoint to validate the story on its own
- Totals: 106 tasks (Setup 9, Foundational 20, US1 32, US2 12, US3 14, US4 5, US5 7, Polish 7)
