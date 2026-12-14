# Chat service compatibility contract

## Existing operations

Keep the existing Ask and conversation operations in the [HTTP API contract](../../001-paper-notebook-graph/contracts/http-api.md).
The topic ID, optional conversation ID, question, optional paper IDs, and optional model
retain their current names and encodings. New whole-topic sends omit scope or pass an
empty list. New fixed sends pass the selected paper IDs. Follow-ups use the persisted
scope and conversation history.

The source controls save changes through the set_conversation_scope endpoint. A missing or null
paper list selects all ready papers. An explicit list selects those papers, including an empty
list while the researcher is editing. The server validates topic membership and saves the
selection for future replies. Previous turns and citations keep their original evidence.

Add `scope_mode` to the conversation read response with values `all_ready` and `fixed`.
Existing `scope_paper_ids` continues to contain the stored selection's surviving topic
members. Current readiness comes from the Sources collection. Older response consumers
still receive the existing fields. If a response omits the new field, the workspace treats
the mode as unknown until a current response is available.

## Stream and reconciliation

- Keep newline-delimited `Started`, `Sources`, `Delta`, `Completed`, and `Failed` events.
  Make the existing `Started` IDs available to the UI callback. Keep model output escaped
  throughout the preview.
- On `Completed`, or after an interruption with a known receipt, read the conversation and
  reconcile by message ID. Completed and verified replies replace provisional output.
  `NotFound` is a usable terminal reply that explains insufficient evidence. A send failure
  or unavailable thread preserves the pending draft.
- With uncertain delivery, use a read-only retry or fresh history. Never automatically
  repeat the Ask request. The Notes stream reader must continue to consume its existing
  progress and terminal results.
- Cite only passages accepted by the existing validation pipeline. Preserve its warnings,
  and present paragraphs without a validated citation as unsupported. The existing
  [grounded answer contract](../../001-paper-notebook-graph/contracts/answer-format.md)
  governs request context, validation, and persisted citation snapshots.
