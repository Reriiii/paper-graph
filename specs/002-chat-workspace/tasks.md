---
description: "Dependency-ordered implementation tasks for Chat Workspace"
---

# Tasks: Chat Workspace

**Input** — [Implementation plan](plan.md), [feature specification](spec.md),
[research decisions](research.md), [data model](data-model.md),
[workspace contract](contracts/workspace.md), [chat contract](contracts/chat.md),
and [validation guide](quickstart.md).

**Format** — Each task has a sequential ID and an exact repository-relative file path.
`[P]` means a task can run alongside the peers identified below once its prerequisites are complete.
`[US1]`, `[US2]`, and `[US3]` map tasks to the corresponding story.

## Phase 1 — Setup

**Purpose** — Prepare reproducible fixtures for the existing Rust and browser checks.

- [X] T001 [P] Generate the existing synthetic PDFs with `cargo xtask fixtures` and verify `fixtures/pdf/generated/paper-title.pdf` is available for the upload check in `specs/002-chat-workspace/quickstart.md`.
- [X] T002 [P] Extend `crates/web/tests/browser_workflows.rs` with two ready papers containing distinct passages, saved live and removed citations, and an encrypted failure. Add the documented stubbed chat and no-key fixture modes with isolated data and deterministic follow-up replies.

## Phase 2 — Foundation

**Purpose** — Establish the shared topic route and source state used by all three stories.

- [X] T003 Add failing topic-index and legacy Ask route checks in `crates/web/src/app.rs`, keeping coverage for malformed IDs and standalone tool paths.
- [X] T004 [P] Set up the topic-keyed workspace in `crates/web/src/pages/workspace.rs`, `crates/web/src/pages/mod.rs`, and `crates/web/src/app.rs`. Share the topic heading and route the index and legacy Ask entry to the same workspace. Preserve full tool routes and the paper query for Chat. Use [`Topic.id`](data-model.md#durable-workspace-records) for the [workspace view's per-topic lifetime](data-model.md#browser-tab-state).
- [X] T005 [P] Extract a reusable topic source collection in `crates/web/src/pages/library.rs` with the existing server load, browser status subscription, stale-refresh guard, and fallback refresh. Keep standalone Library consuming this collection and derive eligibility from [`Source.topic membership` and `Source.status`](data-model.md#durable-workspace-records).

**Checkpoint** — Both workspace entries resolve to the same topic, standalone routes still work, and the Library collection can be mounted once per topic and shared.

## Phase 3 — User Story 1: Carry on a grounded conversation (P1, MVP)

**Goal** — Show a real transcript with grounded streaming, follow-ups, saved history, and draft recovery.

**Independent test** — With the scripted fixture, send two related questions in one thread, open
a citation, then switch away and return. Verify the transcript and separate drafts, including an
interrupted send and a no-key session. Covers FR-004 through FR-006 and SC-002 and SC-005.

### Tests for User Story 1

- [X] T006 [P] [US1] Add chat contract and stream regressions in `crates/web/tests/ask.rs` for the additive scope response, persisted `Started` IDs, contextual follow-ups, insufficient evidence, and key or budget refusal without paid calls. Keep the coverage in `crates/notebook/tests/grounding.rs` for responses with unsupported markers or paragraphs.
- [X] T007 [P] [US1] Add scope read regressions in `crates/store/src/conversations.rs` that distinguish a whole-topic conversation, a fixed selection with surviving members, and a fixed selection whose members were all removed.
- [X] T008 [P] [US1] Add draft and receipt regressions in `crates/web/src/pages/ask.rs` for old stored records, exact multiline drafts, stale or wrong-topic restoration, interrupted delivery, failed reads, and successful reconciliation without a second send.

### Implementation for User Story 1

- [X] T009 [US1] Read scope mode and surviving paper IDs with the same stored conversation snapshot in `crates/store/src/conversations.rs`. Add the response field in `crates/domain/src/chat.rs` using [`Conversation.scope_mode`, `Conversation.scope_paper_ids`, and `Conversation.topic_id`](data-model.md#durable-workspace-records). Preserve the existing scope store and retrieval rules.
- [X] T010 [US1] Wire the additive conversation response and expose the existing `Started` IDs to the stream callback in `crates/web/src/api/ask.rs`. Preserve the request and event shapes in [the chat contract](contracts/chat.md) and verify the existing Notes stream path in `crates/web/tests/notes.rs`.
- [X] T011 [US1] Extend the browser-tab draft state in `crates/web/src/pages/ask.rs`. Use [`Topic draft state.selected`, `Topic draft state.new_question`, `Topic draft state.new_scope`, `Topic draft state.questions`, and `Topic draft state.new draft scope mode`](data-model.md#browser-tab-state). Persist [`Pending turn receipt.origin draft slot`, `Pending turn receipt.submitted text`, `Pending turn receipt.conversation ID`, and `Pending turn receipt.assistant message ID`](data-model.md#browser-tab-state) after `Started` so a refresh can recover the turn by reading it.
- [X] T012 [US1] Implement single-request sending and read-only reconciliation in `crates/web/src/pages/ask.rs`. Use [`Message.id`, `Message.conversation ID`, and `Message.outcome`](data-model.md#durable-workspace-records) and the [receipt matching rules](data-model.md#send-and-recovery-transitions) to replace the pending turn once and clear only its matching completed draft. Keep an editable draft and a read recovery when delivery is ambiguous.
- [X] T013 [US1] Build the Chat transcript and composer in `crates/web/src/pages/ask.rs` and mount them in `crates/web/src/pages/workspace.rs`. Provide starter questions, distinct turns, progress, conversation controls, model selection, and a blocked-state explanation with keyword search. Follow [`Message.role` and `Message.text`](data-model.md#durable-workspace-records) and [`Workspace view.transient loading state`, `Workspace view.pending user turn`, and `Workspace view.response preview`](data-model.md#browser-tab-state).
- [X] T014 [US1] Present persisted evidence, citation warnings, removed-source excerpts, and save-as-note in `crates/web/src/pages/ask.rs` through the existing `crates/web/src/components/citation.rs` reader. Follow [`Message.citation flags`, `Citation.marker`, `Citation.live paper ID`, `Citation.live passage ID`, and `Citation.title, page and excerpt snapshot`](data-model.md#durable-workspace-records) and preserve citation focus restoration.

**Checkpoint** — A researcher can converse, reopen and verify answers, and recover an unsent draft using the existing grounded service.

## Phase 4 — User Story 2: Manage and select sources beside Chat (P2)

**Goal** — Keep source intake, status, management, and chat selection in the workspace.

**Independent test** — Upload a synthetic PDF from Sources, wait for Ready, and select it for a
new chat without refreshing. Verify the composer scope and confirm an encrypted file leads
to its existing recovery. Covers FR-002, FR-003, and SC-003.

### Tests for User Story 2

- [X] T015 [P] [US2] Add source panel regressions in `crates/web/tests/library_page.rs` for topic isolation, Ready-only selection, empty and encrypted recovery, and preservation of the standalone Library page. Cover a paper-scoped entry with a missing or unavailable paper without widening scope.

### Implementation for User Story 2

- [X] T016 [US2] Mount the shared source collection and existing upload, import, status, PDF recovery, metadata, and removal controls in `crates/web/src/pages/workspace.rs` and `crates/web/src/pages/library.rs`. Surface [`Source.ingestion stage` and `Source.failure reason`](data-model.md#durable-workspace-records) through the current recovery controls.
- [X] T017 [US2] Bind Ready-row selection, the explicit all-ready control, and live source status to the composer scope in `crates/web/src/pages/workspace.rs`, `crates/web/src/pages/library.rs`, and `crates/web/src/pages/ask.rs`. Apply [`Topic draft state.new_scope` and `Topic draft state.new draft scope mode`](data-model.md#browser-tab-state) to readiness changes and legacy paper links. Preserve fixed intent when eligible papers disappear.
- [X] T018 [US2] Verify same-visit upload, status updates, selection, and encrypted-PDF recovery with `crates/web/tests/browser_workflows.rs` and the Live Sources walkthrough in `specs/002-chat-workspace/quickstart.md`.

**Checkpoint** — Source activity updates Chat eligibility without a full page refresh or loss of draft text.

## Phase 5 — User Story 3: Discover and open research tools (P3)

**Goal** — Expose all six research actions at desktop and narrow widths and provide a clear return to Chat.

**Independent test** — Open all six entries at 1440 × 900 and 390 × 844. Verify each destination
and the original thread and draft after returning. Confirm opening analysis shortcuts sends no
generation request. Covers FR-001, FR-007 through FR-009, and SC-001 and SC-004.

### Tests for User Story 3

- [X] T019 [P] [US3] Add Notes route checks in `crates/web/tests/notes.rs` for summary, comparison, and overview entry states, valid paper preselection, ordinary Notes fallback, and no generation on arrival.
- [X] T020 [P] [US3] Add workspace route and tool link contract tests in `crates/web/tests/workspace.rs` for the six topic-bound destinations, return links, legacy bookmarks, and accessible pane labels.

### Implementation for User Story 3

- [X] T021 [P] [US3] Make the `tool` query open the requested analysis control in `crates/web/src/pages/notes.rs`. Preserve the ordinary Notes view, paper preselection, and explicit generation controls.
- [X] T022 [P] [US3] Add the six named tool links to `crates/web/src/pages/workspace.rs` and the current topic's return-to-Chat links to `crates/web/src/pages/mod.rs`. Use the destinations in [the workspace contract](contracts/workspace.md#routes).
- [X] T023 [US3] Apply the desktop pane order and narrow-screen switching in `crates/web/src/pages/workspace.rs` and `crates/web/style/main.css`. Follow [`Workspace view.visible pane at narrow widths` and `Workspace view.focus target`](data-model.md#browser-tab-state). Keep inactive panes out of the focus order and retain each pane's state.
- [X] T024 [US3] Verify all tool destinations, keyboard and touch switching, and draft restoration with `crates/web/tests/browser_workflows.rs` and the discovery and navigation walkthroughs in `specs/002-chat-workspace/quickstart.md`.

**Checkpoint** — All six tools are discoverable, preserve topic context, and allow the researcher to resume Chat.

## Phase 6 — Polish and cross-cutting verification

- [X] T025 [P] Describe the completed workspace and offline behavior in `README.md` and align the layout and accessibility guidance in `DESIGN.md` with the rendered interface.
- [X] T026 [P] Run `cargo xtask check` using `xtask/src/main.rs` as the quality gate. Verify formatting, Clippy, offline tests, server and WebAssembly checks, and the existing grounding cases in `crates/notebook/tests/grounding.rs`.
- [X] T027 Run the full walkthrough in `specs/002-chat-workspace/quickstart.md` with `crates/web/tests/browser_workflows.rs`. Confirm the two target viewport sizes, grounded citations and focus, live sources, draft recovery, all tool links, and provider-free operation.

## Dependencies and execution order

| Phase | Run after | Independent work |
| --- | --- | --- |
| 1. Setup | — | T001 and T002 are independent. |
| 2. Foundation | Phase 1 | T003 precedes T004. T005 can run alongside route work in separate files. |
| 3. Chat | Phase 2 | T006, T007, and T008 have distinct test locations. T009 precedes T010. T011 through T014 build the UI and recovery in order after T010. |
| 4. Sources | Phase 2, with Chat integration after T013 | T015 can run alongside Chat work. T016 mounts the source manager. T017 joins Sources and Chat, and T018 verifies the join. |
| 5. Tools | Phase 2, with final integration after T017 | T019 and T020 have separate test files. Once both are written, T021 and T022 have separate implementation files and a shared route contract. T022 follows T017's edits to `workspace.rs`. T023 follows T022 and T024 verifies the combined flow. |
| 6. Verification | Phases 3–5 | T025 and T026 are independent. Finish with T027 against the verified build. |

Each story's tests precede its implementation. The story checkpoints validate each increment
before the final combined walkthrough. Tasks touching the same file run sequentially.

## Parallel examples

| Story | Example |
| --- | --- |
| US1 | Write stream tests in T006, store tests in T007, and local draft tests in T008 concurrently. |
| US2 | Write T015 in the Library integration suite while US1's stream and transcript work proceeds. Join with the composer in T017. |
| US3 | Write Notes contract tests in T019 and workspace route tests in T020 concurrently, then work on the Notes controls and Tools links in separate files. |

## Implementation strategy

**MVP** — Complete setup, foundation, and User Story 1. Demonstrate new and reopened
conversations, contextual replies, citation verification, and draft recovery in the offline fixture.

**Incremental delivery** — Add live source management and source selection in User Story 2,
then integrate research shortcuts and responsive navigation in User Story 3. Validate each
increment using its independent test. Run the full quality gate and hydrated walkthrough after all three stories.
