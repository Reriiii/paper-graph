# Chat Workspace data model

## Durable workspace records

| Entity | Fields and relationships | Invariants |
| --- | --- | --- |
| Topic | Existing ID, name, description, source associations, conversations, and notes | A workspace belongs to one topic. Switching topics changes the data owner. |
| Source | Existing paper ID, title and metadata, topic membership, status, ingestion stage, and failure reason | Selectable for Chat only while a member of the active topic and Ready. PDF, DOI, arXiv, status updates, and recovery use the existing Library rules. |
| Conversation | Existing ID, topic ID, title, stored scope, and ordered messages | The selected papers can change between replies. A fixed selection with zero remaining eligible papers stays fixed until the researcher changes it. |
| Message | Existing ID, conversation ID, role, text, outcome, and citation flags | Use persisted IDs to reconcile the transcript. A failed or unfinished assistant turn does not count as a completed answer. |
| Citation | Existing marker, optional live paper and passage IDs, title, page and excerpt snapshot | The IDs identify a validated source. The snapshot remains available when its live passage is removed. |

Read the scope mode and surviving paper IDs with the same conversation snapshot.
Existing SQLite `NULL` scope is `all_ready`. A stored array represents `fixed`, even if
membership filtering or deletion leaves it empty. For a whole-topic conversation,
eligibility follows live readiness. For a fixed one, intersect the stored selection
with current ready topic members. Adding an individual paper keeps the papers already selected.

## Browser-tab state

Keep the `paper-graph:ask-drafts:{topic}` key and the existing serialized field names.
Add defaulted fields so prior draft records can still load.

| Record | Fields | Validation and lifetime |
| --- | --- | --- |
| Topic draft state | `selected` conversation ID, `new_question`, `new_scope` paper IDs, `questions` keyed by conversation ID, new draft scope mode, and the last applied paper bookmark | Legacy nonempty `new_scope` implies fixed. Legacy empty implies all ready. Keep fixed intent when eligibility changes. The all-ready control resets the current selection. A successfully submitted new conversation starts a fresh draft slot. Restore a selected conversation only after checking its topic. Reopening the same paper link on refresh restores the conversation started from that link. |
| Pending turn receipt | Origin draft slot, submitted text, conversation ID, and assistant message ID | Store after `Started` to support read-only reconciliation on refresh. Match the same topic, message ID, and submitted draft before clearing text. Keep the draft if storage or transcript recovery fails. |
| Workspace view | Visible pane at narrow widths, transient loading state, pending user turn, response preview, and focus target | Key the view by topic. Default to Chat on narrow entry. Pane switches leave the draft and live source collection mounted. Store preview text only in memory. |

Preserve the user's editable draft text, including line breaks. Validate submissions
through the existing Ask limits and on the server. An empty or whitespace-only message
stays unsent. Starter questions fill an empty composer. A paper-scoped link preselects
its paper for a new conversation after topic and readiness checks. An unavailable selection
leaves the text intact and asks the researcher to revise the scope.

## Send and recovery transitions

| From | Event | To and effect |
| --- | --- | --- |
| Editing | Explicit send with eligible sources | Submitting. Keep the text in its draft slot and show the user's pending turn once. |
| Submitting | `Started` | Streaming. Record the persisted IDs and use progress and provisional text as responses arrive. |
| Streaming | `Completed`, or recovery finds a stored `Answered` or `NotFound` reply for the ID | Load the stored conversation and replace the pending turn. Clear the matching draft if its text still matches what was sent. |
| Submitting or streaming | Failure, disconnect, or reload | Reconcile by receipt if available. Keep the draft while delivery is uncertain or the stored reply failed. Show how to reopen or retry loading the conversation. |
| Any send state | Conversation refresh temporarily fails | Preserve the saved IDs and text. Retry the read without reissuing a send. |

Persisted conversation history remains authoritative. A stored assistant reply with
no terminal outcome, `Error`, or `RefusedBudget` keeps the draft. One user action starts
one request. An unknown delivery state may require the user to inspect history before
choosing to send again.
