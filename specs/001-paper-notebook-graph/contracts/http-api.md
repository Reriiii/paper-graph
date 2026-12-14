# Contract: HTTP API and Server Functions

All endpoints are served on `http://127.0.0.1:<port>` only and pass through the **localhost
guard** (research R2): wrong `Host` → `421 Misdirected Request`; a state-changing request with
a foreign `Origin` → `403`.

Leptos server functions are `POST /api/<name>` with JSON (or URL-encoded) input. The Rust
signatures below are the contract. Types come from the `domain` crate and are shared by server
and client. Every function returns `Result<T, AppError>`.

## Error model

```rust
enum AppError {
    NotFound { entity: &'static str },
    Validation { field: String, message: String },      // user-fixable input problem
    Duplicate { existing: PaperId },                    // FR-006: offer reuse
    LimitExceeded { what: LimitKind, limit: String },   // FR-009 file/page limits
    BudgetExceeded { limit_usd: f64 },                  // FR-033
    ModelUnavailable { reason: String },                // OpenAI unreachable/misconfigured
    ScholarlyUnavailable { source: String },            // arXiv/OpenAlex/Crossref down
    Internal { incident_id: String },                   // details only in the local log
}
```

Messages are plain language, never stack traces (Principle III).

## Topics (US1)

| Server fn | Input | Output | Notes |
|---|---|---|---|
| `list_topics` | – | `Vec<TopicSummary>` (id, name, paper_count, updated_at) | |
| `create_topic` | `name, description?` | `TopicId` | `Validation` if empty or duplicate name |
| `update_topic` | `id, name?, description?, similarity_threshold?` | `()` | |
| `delete_topic` | `id` | `()` | Papers remain in the library |

## Papers and library (US1)

| Server fn / route | Input | Output | Notes |
|---|---|---|---|
| `POST /api/upload` *(Axum route, multipart)* | `topic_id`, one or more `file` parts | `Vec<UploadResult>` per file: `Accepted { paper_id }` \| `Duplicate { existing }` \| `Rejected { reason }` | Streams to a temp file; stops reading at 50 MB; checks `%PDF-` magic. `Duplicate` leaves membership unchanged. |
| `import_identifier` | `topic_id, identifier: String` (DOI, arXiv ID, or URL containing one) | `ImportResult`: `Accepted { paper_id, status }` \| `Duplicate { existing }` | Status `processing` or `metadata_only` (FR-003). `Validation` if unparseable; `NotFound` if unknown. `Duplicate` leaves membership unchanged. |
| `list_papers` | `topic_id, filter { status?, author?, year_range?, text? }` | `Vec<PaperSummary>` | |
| `get_paper` | `paper_id` | `PaperDetail` (metadata, status, failure_reason, topics, references summary) | |
| `update_paper_metadata` | `paper_id, title?, authors?, year?, abstract?` | `()` | Records `user_edited_fields` (FR-004) |
| `add_paper_to_topic` / `remove_paper_from_topic` | `paper_id, topic_id` | `()` | FR-007 / FR-008 |
| `delete_paper` | `paper_id` | `()` | Removes file, passages, references; citations keep snapshots |
| `retry_paper` | `paper_id` | `()` | `failed` → `processing` |
| `reprocess_paper` | `paper_id` | `()` | `ready` → `processing` with a new extraction job. Requires the paper to have no active jobs. |
| `attach_pdf` *(multipart route)* | `paper_id`, `file` | `UploadResult` | For `metadata_only` papers |
| `paper_status_stream` | `topic_id` | stream of `PaperStatusEvent { paper_id, status, stage, failure_reason? }` | Drives live status in the library |
| `GET /files/{paper_id}.pdf` | – | the original PDF, `Content-Type: application/pdf`, `Content-Disposition: inline` | Supports `#page=N` deep links (FR-010) |
| `get_paper_text` | `paper_id, around_passage?: PassageId` | `PaperText { pages: Vec<PageText>, highlight?: CharRange }` | Text view with the passage highlighted (FR-010) |

## Questions and answers (US2)

| Server fn | Input | Output |
|---|---|---|
| `list_conversations` | `topic_id` | `Vec<ConversationSummary>` |
| `get_conversation` | `conversation_id` | `Conversation { messages, citations }` |
| `ask` *(streaming)* | `topic_id, conversation_id?, question, scope_paper_ids?, model?` | stream of `AnswerEvent` (below). `model` accepts a built-in Ask model ID and defaults to the configured answer model. |
| `delete_conversation` | `conversation_id` | `()` |

```rust
enum AnswerEvent {
    Started { conversation_id: ConversationId, message_id: MessageId },
    Sources { sources: Vec<SourceRef> },   // S1..Sn → paper, page, short quote (shown before text)
    Delta { text: String },                // raw streamed text incl. [S#] markers
    Completed {
        outcome: Outcome,                  // Answered | NotFound
        citations: Vec<CitationView>,      // validated markers only (FR-014)
        flags: Vec<AnswerFlag>,            // InvalidCitationsRemoved, HasUncitedParagraphs
    },
    Failed { error: AppError },            // ModelUnavailable, BudgetExceeded...
}
```

The client renders `Delta` text progressively. On `Completed`, it re-renders using the
**validated** citation list, so any removed marker disappears.

Transport: a streaming server function (server_fn streaming text/WebSocket protocol, research R1).
The event sequence above is the contract, whatever the transport.

## Search (US4)

| Server fn | Input | Output |
|---|---|---|
| `search` | `topic_id, query, mode: Hybrid \| Keyword, filter { paper_ids?, author?, year_range? }, limit: 1–50` | `{ hits: Vec<SearchHit { passage_id, paper_id, paper_title, page_start, section?, snippet, highlights?, score }>, degraded: bool }` |

`Keyword` mode needs no network (FR-025). `Hybrid` falls back to `Keyword` and sets
`degraded: true` when embeddings are unavailable.
`highlights` contains ordered, half-open character ranges within `snippet`.

## Graph (US3)

| Server fn | Input | Output |
|---|---|---|
| `get_graph` | `topic_id, filter { kinds?, year_range?, author? }` | `GraphView { nodes: Vec<Node { paper_id, title, year, degree, x, y, status }>, edges: Vec<Edge { id, kind, from, to, directed, label, origin }> }` |
| `get_connection` | `connection_id` | `ConnectionDetail { evidence, papers }`. For `similar` without a description, generates it once (paid, `utility_model`) |
| `add_connection` | `topic_id, from, to, label, note?, directed` | `ConnectionId` (origin `manual`) |
| `update_connection` / `delete_connection` | manual connections only | `()` |
| `override_connection` | `connection_id, action: Hide \| Remove \| Restore` | `()` (automatic connections, FR-020) |
| `pin_node` | `topic_id, paper_id, x, y` / `unpin_node` | `()` |

## Analysis and notes (US5)

| Server fn | Input | Output |
|---|---|---|
| `summarize_paper` *(streaming)* | `topic_id, paper_id` | `AnswerEvent` stream. Text sections: Problem, Method, Data, Findings, Limitations |
| `compare_papers` | `topic_id, paper_ids (2–8), aspects: Vec<String> (1–8)` | `ComparisonTable { rows: paper, cols: aspect, cells: Cell::Cited { text, citations } \| Cell::NotReported }` |
| `topic_overview` *(streaming)* | `topic_id` | `AnswerEvent` stream |
| `save_note` | `topic_id, kind, title, content \| from_message_id \| comparison` | `NoteId` |
| `list_notes` / `get_note` / `update_note` / `delete_note` | | |

## Settings and usage (FR-033, FR-034)

| Server fn | Input | Output |
|---|---|---|
| `get_settings` | – | `SettingsView` (models, limits, which keys are configured: **booleans only, never the keys**) |
| `update_settings` | `answer_model?, utility_model?, monthly_limit_usd?, similarity_defaults?` | `()` |
| `usage_summary` | `period: Month(yyyy-mm)` | `UsageSummary { total_usd, by_topic, by_operation, limit_usd, remaining_usd }` |
| `check_models` | – | `ModelCheck { answer_model_ok, utility_model_ok, embedding_model_ok, message? }` |
