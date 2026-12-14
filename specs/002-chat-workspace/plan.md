# Implementation Plan: Chat Workspace

**Branch** `002-chat-workspace` · **Date** 2026-12-14 · **Spec** [Chat Workspace](spec.md)

## Summary

Open each topic in a workspace with Sources, Chat, and Tools. Reuse the source manager,
grounded Ask service, citation reader, and analysis views. Make source scope visible in
Chat and give each of the six existing research tools a direct entry.

## Technical Context

- **Language and version** — Rust 1.100.1, Edition 2024, with a Rust-to-WebAssembly client.
- **Dependencies** — Existing Leptos and Leptos Router 0.8, Axum 0.8, and SQLite through
  `rusqlite`. Keep current OpenAI provider interfaces, styling assets, and build tools.
- **Storage** — Existing local SQLite data and browser-tab draft storage.
- **Target** — Loopback-only server and desktop and mobile web browsers.
- **Testing** — Rust workspace tests, existing offline grounding fixtures and model stubs,
  and hydrated browser checks against synthetic topics.
- **Performance** — Display the workspace promptly, show the submitted turn before the
  first response event, and keep the same source view live across readiness changes.
- **Constraints** — Retain legacy routes, model settings, source boundaries, and evidence
  verification. Keep local source actions usable with generation unavailable.
- **Scope** — One topic workspace, three panes, and six tool entries.

## Constitution Check

| Principle | Before Phase 0 | After Phase 1 |
| --- | --- | --- |
| I. Rust Only | Pass. Application and test changes use the existing Rust workspace. | Rust owns UI state, persistence, streaming, and test fixtures. No new dependency is required. |
| II. Grounded, Cited Answers | Pass. Preserve retrieval scope, citation validation, and insufficient-evidence responses. | Persisted verified answers and citation snapshots remain authoritative. Provisional text is labeled, and incomplete coverage remains visible. |
| III. Robust Ingestion | Pass. Reuse guarded ingestion and safely render untrusted source and model text. | Keep current ingestion guards and prompt separation. Validate paper IDs and topic membership and escape provisional and final content through the established paths. |
| IV. Test-Backed Changes | Pass. Cover all stories offline and specify hydrated browser acceptance checks. | The validation guide covers offline and stubbed chat, live scope eligibility, focus, and each tool destination. |
| V. Simplicity First | Pass. Reuse current services and storage. Investigate compatibility at the UI handoff. | One topic-keyed view, one source collection, and an additive scope field reuse the existing infrastructure. |

## Phase 0 — Research

[Research decisions](research.md) document routing, responsive panes, source status,
scope compatibility, stream reconciliation, and the fixture strategy. The research
identified two gaps in the current UI boundary. Conversation reads need explicit scope
semantics, and Chat needs the stream's existing persisted message IDs for recovery.

## Phase 1 — Design

Map the topic index and existing Ask links to a workspace. Keep the full-page tools and
compose their navigation around the same topic. Make the workspace the owner of the
source collection while retaining the Library form, management actions, and live status
logic. Source checkboxes edit a new chat's scope and show the eligible selection next
to the composer. Use one mounted panel tree at every width. Remember desktop panel
visibility and widths in browser storage. Constrain widths to preserve Chat, support
pointer and keyboard resizing, and retain the pane switcher on small screens.

Build Chat over the existing conversation service. Render the pending user turn once
and reconcile with the stored assistant message. Keep draft recovery local to the
browser tab, including the topic's selected model. Keep scrolling inside the transcript
so the composer stays in place. Carry forward the cited-passage reader and save-as-note.
Show all six named tool links by default on desktop. The three analysis shortcuts open
existing controls with an explicit generation action.

Use the [data model](data-model.md), [workspace contract](contracts/workspace.md),
[chat contract](contracts/chat.md), and [validation guide](quickstart.md) as the
implementation and verification boundaries.

## Project Structure

### Citation PDF preview

Live citations open a same-origin preview at the cited page. The existing
`pdf_oxide` dependency locates the saved passage and annotates an in-memory
copy in a bounded child process. The stored PDF and its download endpoint
remain authoritative. The reader offers extracted text when a PDF or
highlight is unavailable. Citation buttons show the marker and page and
provide the paper title as an accessible name and tooltip.

### Documentation

```text
specs/002-chat-workspace/
├── plan.md
├── research.md
├── data-model.md
├── contracts/
│   ├── chat.md
│   └── workspace.md
└── quickstart.md
```

### Source code

| Area | Expected changes |
| --- | --- |
| Topic shell | `crates/web/src/app.rs` and `crates/web/src/pages/` compose the workspace and preserve tool and legacy routes. |
| Sources and Chat | `crates/web/src/pages/library.rs` and `ask.rs` share topic source state and present the transcript, scope, and composer. |
| Tools and style | `crates/web/src/pages/notes.rs` handles analysis shortcuts. `crates/web/style/main.css` applies responsive layout using the existing palette and type. |
| Scope and streaming | `crates/domain/src/chat.rs`, `crates/store/src/conversations.rs`, and `crates/web/src/api/ask.rs` expose scope metadata and reuse the existing stream IDs. |
| Verification | `crates/web/tests/` covers route and browser fixtures, with grounding and persistence checks at the notebook and store boundaries. |

The feature sits in the web crate and uses the current domain and store interfaces.
No new endpoint, stored schema, provider, or background service is needed.
