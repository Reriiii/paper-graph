# Research decisions

## Topic workspace and responsive navigation

**Decision** — Use one topic-keyed workspace for the topic index and legacy Ask route.
Compose Sources, Chat, and Tools once, in that order. At narrow widths, use a labeled
group of native pane buttons and hide the inactive panes through CSS. Keep the topic
source scope and draft mounted while the panes switch.

**Rationale** — The existing parent layout already owns the topic heading and route
boundary. Keeping the panel tree stable lets server rendering and hydration agree on
its structure. Standard buttons support keyboard activation and can announce the
selected pane with `aria-pressed`. [Current topic shell](../../crates/web/src/pages/mod.rs) · [WAI button guidance](https://www.w3.org/WAI/ARIA/apg/patterns/button/)

**Alternatives considered** — Duplicating desktop and mobile views would duplicate state
owners. Replacing the side panes with separate routes would interrupt the active chat.

## Source collection and eligibility

**Decision** — Share one topic source collection between the existing Library controls
and the workspace scope selector. Preserve the initial server resource, browser status
subscription, refresh fallback, and stale-response guard. Derive selectable rows from
confirmed topic membership and Ready status.

**Rationale** — Library already reconciles changes from its upload, import, and management
actions and compensates for status events that lack titles and topic membership. Sharing
that collection keeps the composer and source rows consistent when ingestion completes.
Leptos resources can carry initial data from the server into hydration. [Library state](../../crates/web/src/pages/library.rs) · [Leptos resource documentation](https://book.leptos.dev/async/10_resources.html)

**Alternatives considered** — A second Ready-only resource would need to track refreshes
and membership independently. Polling the entire collection from both panes adds redundant work.

## Saved scopes and tab drafts

**Decision** — Expose the stored conversation's scope mode alongside the existing paper
IDs, and read both in the same transaction. Retain the per-topic session-storage key
and existing draft fields. Add defaulted fields for draft scope intent and a pending turn receipt.

**Rationale** — The store already distinguishes a whole-topic conversation from a fixed
selection whose papers have all been removed. The current UI receives only surviving
IDs and cannot distinguish the two when the list is empty. The browser's tab-scoped
storage fits the established refresh and navigation behavior. [Conversation store](../../crates/store/src/conversations.rs) · [Current draft storage](../../crates/web/src/pages/ask.rs) · [MDN session storage](https://developer.mozilla.org/en-US/docs/Web/API/Window/sessionStorage)

**Alternatives considered** — Inferring scope from a nonempty list would silently
mislabel an emptied selection. A database migration or server draft storage would add
persistence work without improving the same-tab workflow.

## Grounded streaming and interrupted sends

**Decision** — Keep the Ask endpoint, stream, and evidence validation. Surface the
existing `Started` IDs to Chat so it can reconcile optimistic turns with persisted
messages. Show escaped, clearly provisional deltas and make citations and save actions
available from the validated stored response.

**Rationale** — The server stores the turns before emitting `Started` and stores the
validated reply and its citation snapshots before emitting `Completed`. A disconnect
can hide either event. The receipt supports a read-only recovery even after refresh.
When no receipt arrived, the UI preserves the draft and can refresh conversation history.
The assistant's bounded conversation context and relevance gate already support scoped
follow-ups and insufficient-evidence outcomes. [Ask service](../../crates/notebook/src/ask.rs) · [Stream decoder](../../crates/web/src/api/ask.rs) · [Answer validation contract](../001-paper-notebook-graph/contracts/answer-format.md)

**Alternatives considered** — An automatic resend can create duplicate persisted turns
or paid requests. A new streaming protocol would duplicate the current grounding path.
A presentation that treats live deltas as verified evidence would expose unsupported claims.

## Research tool entry points

**Decision** — Keep the existing Search, Graph, and Notes destinations. Deep-link to
the summary, compare, and overview controls with a `tool` query value on Notes.
Keep legacy paper preselection and a visible link back to the current topic's Chat.

**Rationale** — Notes already provides all three generation actions and their validation.
A shortcut can reveal the relevant control without dispatching a model request.
The existing Search keyword mode provides a no-key recovery path. [Analysis controls](../../crates/web/src/pages/notes.rs) · [Search controls](../../crates/web/src/pages/search.rs)

**Alternatives considered** — Separate analysis pages would duplicate paper selection,
status, and saved-note behavior. Running a tool immediately would bypass its inputs and
the user's decision to spend model usage.

## Verification without a provider key

**Decision** — Extend the existing two-layer verification. Use offline Rust coverage
for routes and stream and scope behavior. Give the existing browser fixture a scripted
generation mode alongside its current no-key mode.

**Rationale** — The browser fixture already serves an isolated synthetic topic, saved
citations, and failed source examples. The current no-key mode cannot exercise a fresh
stream or contextual turn. A second ready source and a deterministic model script let the
fixture cover both without external requests. [Browser fixture](../../crates/web/tests/browser_workflows.rs) · [Existing Ask tests](../../crates/web/tests/ask.rs)

**Alternatives considered** — A paid-key test would be less reproducible and would make
the test environment depend on a provider. Static rendering alone cannot verify hydrated
source updates, keyboard focus, and same-tab draft restoration.
