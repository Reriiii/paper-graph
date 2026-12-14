# Topic Evidence Graph Contracts

Use the existing Leptos JSON server functions and Ask stream. All identifiers are local to the workspace. Requests are validated against current topic membership and readiness on the server.

## Topic graph and connection inspector

| Interface | Contract |
|---|---|
| `GET /topics/{topic}/graph` | Existing topic overview. Selecting a paper highlights its visible immediate neighbors and fills a grouped relationship list. Directional rows identify incoming or outgoing citations. Selecting a list row or edge opens that single connection. Clear selection restores the overview. |
| `POST /api/get_graph` | Existing topic and filter input. `GraphEdge.kind` gains `shared_references`. Its optional `shared_work_count` is positive for that kind. Year, author, edge-kind filtering, and the client similarity threshold remain view controls. Several kinds for the same pair remain distinguishable. |
| `POST /api/get_connection` | Existing connection ID plus an optional expected topic, kind, and endpoint tuple. The graph inspector always supplies the tuple. A stale, mismatched, or unavailable automatic relationship returns an explicit refresh or unavailable outcome. Existing callers using only the ID remain valid. A citation includes the current bibliography entry and a passage link when available. Manual notes are labeled as annotations. |
| `POST /api/get_shared_references` | Accepts the scoped expected edge tuple and an `offset` with optional `limit`. The default is 20 and the maximum is 50. Returns the distinct work count, pairs of current entries in stable work-key order, and the next offset when more remain. Reject unrelated, stale, or suppressed edge identities on the visible inspector path. |
| `POST /api/override_connection` | Existing Hide, Remove, and Restore operations apply to shared-reference edges like other automatic kinds. Restoring a suppressed relationship requires finding the applicable current edge. |

Each shared-reference row identifies the work and includes one raw bibliography entry, original ordinal, and source origin for each endpoint. The row requires both witnesses. A bibliography entry is shown as source text with its provenance. It can be from parsed text or local provider metadata. Keep the existing metered, on-demand similarity explanation path. If generation or its evidence is unavailable, the inspector still shows the relationship and its evidence state.

Graph and evidence detail remain operable with keyboard and pointer. Use native HTML buttons for the grouped relationships and pair actions. Maintain focus indication and Enter and Space on selectable SVG controls. A direct citation is reachable by activating the paper, the relationship row, and the passage link. Parallel edges get distinct visual labels and remain individually reachable through the relationship list. Selection highlighting and the existing stricter neighbor filter are independent.

## Pair comparison and Ask

| Interface | Contract |
|---|---|
| Graph selection | Two ready papers are selectable through a topic-scoped picker or by taking the endpoints of an eligible connection. Eligibility for pairing uses topic membership and ready source text, independent of graph display filters. Changing the focused node or edge leaves the user's pair intact. |
| `POST /api/compare_papers` | Existing payload `{ topic_id, paper_ids, aspects }`. Graph sends exactly two distinct paper IDs plus the fixed aspects defined in the [data model](../data-model.md). Generate on explicit activation, account for the model call through the current analysis path, and discard late results for obsolete selections. Each supported cell opens an exact passage. If the sources give insufficient evidence for a cell, display an unavailable value. |
| `GET /topics/{topic}/ask?paper={first}&paper={second}` | Starts a fresh two-paper draft after existing draft state loads. Show both requested sources before Send. After recording the launch result in draft state, replace the URL without the consumed pair values so a reload restores the active thread or draft. Returning through the graph action always launches a fresh pair. Preserve one-value `?paper=` bookmarks and saved conversations. |
| `POST /api/ask` | Existing stream contract with an optional `graph_pair` for the first send. When present, require a new conversation, two distinct positive IDs, a fixed scope exactly matching the pair, current topic membership, and ready passages for both papers. Reject an invalid or partial pair before creating a turn or calling the model. Other Ask callers keep the existing contract. |
| `GET /papers/{paper}?passage={id}` and citation reader | Existing source navigation hooks. Verify the requested passage belongs to the paper. An unavailable live passage is labeled as unavailable. Historical snapshots use the existing reader behavior. |

When a selected paper is unavailable, keep the valid selection and show the reason beside the affected action, such as processing, missing text, or membership removal. When generation is unavailable, keep source evidence visible and surface the existing structured provider error. Factual findings that require evaluation conditions link to the evidence for those conditions. Conflicting or qualifying findings require support from the relevant papers.

## Graph-assisted Chat retrieval

- Local setting proposal: `[graph] assisted_chat = false`. A pilot can opt in. Missing settings use baseline. SC-004 and SC-005 govern any change of the shipped default.
- An eligible question has a citation, relationship, or comparison purpose and one or more identified in-scope papers. Derive anchors from an explicit selection appropriate to the question or an unambiguous title or identifier. Questions without useful anchors follow baseline retrieval.
- Resolve the effective ready scope before querying the graph. Read active edges and passage evidence in the current topic snapshot. Hidden and removed links are excluded. Citations, then exact shared references, then similarity guide a stable shortlist of at most three additional ready papers. Manual annotations supply display context. Both endpoints of a followed link must be in scope. A directed citing passage between selected papers can help even when the shortlist is empty.
- Require topic, readiness, body passage, scope, and per-passage question relevance for every graph candidate. Use the same query embedding and existing passage search signals. A keyword on a paper title alone and edge weight alone cannot admit an extra passage. Only the validated passages enter the prompt as source data.
- Preserve the best eligible baseline hit, deduplicate by passage ID, and let at most two relevant graph passages into the same output budget, preferring a missing requested paper's relevant evidence. Fall back to baseline for an unavailable graph, absent qualified candidates, or ineligible question. A comparison can return evidence for one side with an explicit gap for the other. With no adequately relevant material, return the existing insufficient-evidence outcome.
- Reuse existing stream event types and citation resolution. For graph-assisted turns, publish progress and selected evidence, buffer the draft answer, validate citations and current source identity, and publish only validated answer text or a controlled evidence-gap result. This avoids briefly showing an uncited statement while the answer is still being validated.
