# Chat Workspace validation guide

## Prerequisites

Use the repository's pinned Rust toolchain and `cargo-leptos`. Run from the repository
root. Use synthetic sources and the model stub for these checks. The fixture must run in
a separate temporary workspace and must require no provider credentials.

## Automated checks

```powershell
cargo xtask check
```

The quality gate generates PDF fixtures, runs formatting and warning-free Clippy,
and runs the workspace and web server suites. It also checks the WebAssembly client.
Include regression coverage for the topic index and legacy Ask routes, Notes tool
selectors, fixed scopes after source removal, and stored turn reconciliation.

## Browser fixture

After implementation, run the existing fixture in a dedicated PowerShell session.
The initial run exercises the no-key path. It prints the loopback address to open.

```powershell
cargo leptos build --frontend-only
$env:LEPTOS_OUTPUT_NAME = 'paper-graph'
$env:RUSTFLAGS = '--cfg erase_components'
$env:PAPER_GRAPH_BROWSER_CHAT = '0'
cargo test -p paper-graph --features ssr --test browser_workflows serve_browser_fixture -- --ignored --nocapture
```

Stop the fixture with Ctrl+C and rerun the test with
`$env:PAPER_GRAPH_BROWSER_CHAT = '1'` to enable scripted generation. The fixture
needs two ready papers with distinct passages, a saved conversation with a live and
a removed citation, and a failed encrypted PDF. Use the generated
`fixtures/pdf/generated/paper-title.pdf` for the upload check.

## Acceptance walkthrough

1. **Workspace and tool discovery** — At 1440 × 900, open a topic and confirm that Sources,
   Chat, and all six tool names are visible in the expected order. At 390 × 844, use the
   pane buttons by keyboard and touch. Confirm selected-state announcements, readable labels,
   and a viewport that fits without page-level horizontal scrolling.
2. **Two-turn chat** — In scripted mode, select one of the ready papers in Sources, choose a
   starter question, and confirm that the composer fills without sending. Send a question
   and contextual follow-up. Watch the user turn and response appear, then reopen the
   conversation from history. Confirm both turns remain and evidence comes from the selected
   paper. Open a citation and verify the highlighted passage, then close the reader with
   Escape and confirm focus returns to the marker. Repeat with the saved removed-source
   citation and confirm its excerpt is readable.
3. **Drafts and interruption** — Type different drafts in two threads and switch between them.
   Refresh the page and check the active thread and exact text. Exercise an interrupted stream
   and a failed conversation read. Confirm the draft survives, the recovery read issues no
   second Ask request, and a persisted reply appears only once.
4. **Live Sources** — Add the valid generated PDF from the workspace. Once it reaches Ready,
   select it for a new conversation without a page refresh. Check that the composer reflects
   the source selection. On the encrypted fixture entry, activate the recovery action and
   confirm the uploader opens and receives focus.
5. **Tool navigation** — Open each entry, including all three analysis shortcuts. Verify the
   target belongs to the current topic, the corresponding controls open, and opening an analysis
   sends no generation request. Return via Chat after each tool and verify that the previous
   conversation and draft are intact. Repeat at the narrow width and include a legacy
   paper-scoped Ask link. Refresh the link after starting a conversation to check that its
   thread and draft return.
6. **No-key workflow** — In the fixture's no-key mode, confirm that the composer accepts text,
   explains why it cannot send, and links directly to Keyword only search. Search for a known
   phrase, then return to Chat and check the draft.

7. **Panel controls** — Drag each divider, resize with the arrow keys, and reload. Check both
   widths, then hide both panels. Open and dismiss a citation and verify Tools returns to its
   hidden state. Use the composer's source control to reopen Sources. Restore both panels and
   double-click each divider to reset.
8. **Long chats** — In a fresh scripted fixture, choose a non-default model and send three
   long messages. Confirm the chosen model in all three requests and after reload. The transcript
   should scroll while the composer stays in view and the document fits the viewport.

Expected states and compatibility cases are defined in the [workspace contract](contracts/workspace.md)
and [chat contract](contracts/chat.md).
