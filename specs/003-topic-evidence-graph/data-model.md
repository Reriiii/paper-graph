# Data Model: Topic Evidence Graph

## Topic and paper membership

- Keep `TopicId`, `PaperId`, and `topic_paper` as the authority for graph nodes. Ready status and the availability of at least one live body passage determine eligibility for the graph's comparison and Chat actions.
- Add a persisted graph refresh flag to topic state, initially set for upgraded and new topics. Set it atomically with changes to membership, reference or passage batches, and graph-relevant paper metadata or indexing state. Update it by affected paper and topic. A paper can belong to several topics.
- The normal rebuild checks current topic membership, refreshes computed links and positions, and clears the flag in one database transaction. Existing eager rebuild entry points remain available. A graph request can lazily rebuild an outdated topic. Chat uses a read-only view of current graph data and falls back when that data is unavailable.

## Paper connection

| Field | Meaning and validation |
|---|---|
| Identity | Existing positive connection ID and unique tuple of topic, kind, and endpoint paper IDs. A read from the inspector verifies the complete tuple because an obsolete edge's ID can be reused. |
| Kind | `cites`, `shared_references`, `similar`, or `manual`. The first three are automatic. |
| Direction | Direct citations preserve citing-to-cited order. Shared-reference and similarity edges have ascending endpoint IDs and are undirected. Manual edges keep the current user-supplied order and direction. |
| Evidence | Existing evidence for citation, similarity, and manual annotations. Shared-reference evidence contains a positive distinct-work count. |
| Visibility | A per-topic and per-kind override keyed by the endpoint pair, with existing hidden, removed, and restored states. Another kind for the same pair has its own visibility. |
| Layout | Existing positions and pins. Each visible endpoint pair contributes one spring to the layout. Relationship types remain separately selectable even when their endpoints coincide. |

Migration 0002 recreates the two constrained connection tables with the expanded kinds, copies rows and IDs, and recreates the indexes in the current versioned migration transaction. `graph_layout` and authored data retain their existing storage. Fresh and v1-upgraded databases must satisfy `foreign_key_check`.

## Shared work and bibliography witnesses

- A work key is a namespaced, normalized DOI, arXiv ID, or OpenAlex work ID. Use only exact stored identifiers. If an entry explicitly contains multiple identifiers, they can link aliases. Reject an alias group with competing identifiers in the same namespace. Use a deterministic canonical key for valid groups, with DOI, arXiv, then OpenAlex precedence.
- The proposed `topic_reference_work` projection stores `topic_id`, `paper_id`, `work_key`, and one representative `reference_id`. The first three fields form its key. Choose the earliest bibliography ordinal for a duplicate work on the same paper. Foreign keys bind the row to current topic membership and a current reference and cascade on deletion. Reads additionally verify that the reference belongs to the paper recorded in the witness.
- Group current witnesses by work key and count each shared work once for each distinct topic-paper pair. Recompute the witnesses, counts, and edges in the existing graph transaction. An outside work has a bibliography witness and can contribute a shared work count.
- On detail reads, join the two endpoint witness sets on canonical work key and return stable, paged pairs of the original bibliography entries, their ordinals, and the stored extraction or metadata origin. Only the count travels in the graph overview. Entries stay in the existing reference store.

## Connection and answer evidence freshness

- A graph citation points to a current reference entry and a current citing passage when available. Verify the reference belongs to the citing paper and resolves to the current relationship. Verify passage ownership, live location, and quoted content before using the passage. Bibliography-only citations remain inspectable.
- Similarity evidence uses current body passages from both endpoints. Existing generated descriptions and their passage IDs are cleared when either supporting passage is invalidated. A stale or missing passage has an explicit unavailable state in the inspector. An in-flight response must be checked against current evidence before display or caching.
- Graph-launched comparison cells reuse `ComparisonTable`, `Cell`, and `CitationView`. Each admitted cell cites at least one live passage of its paper. Recheck paper identity, topic membership, passage ownership, and the source excerpt and location before returning results. Refreshes that invalidate a pair or citation clear the affected graph comparison result. Existing saved notes and historical Chat snapshots remain records of past work.
- Graph-assisted retrieval ranks live, body-only passages within a ready conversation scope. At finalization, recheck source identity, location and excerpt, and scope membership for newly produced evidence. Durable message citations keep their existing source snapshots.

## Comparison, Chat scope, and evaluation cases

| Entity | Fields and state |
|---|---|
| Graph pair | Exactly two distinct topic paper IDs, in the user's selected order. Client state starts empty, permits one paper, then allows both actions when both are ready. If either paper is invalid, the other selection stays visible and the action reports which source needs attention. |
| Graph comparison | Two paper rows and fixed aspects of method, dataset or study population, evaluation measure, findings, and evaluation conditions. Transpose the existing matrix for the graph panel so each paper has a column. Each cell stores its existing cited or unavailable state. Results are bound to the selection and current evidence for the panel. |
| Chat scope | Existing all-ready and fixed modes. A graph pair is a one-shot request for a new fixed draft with exactly both IDs. The server rechecks both on the first send and stores the existing fixed scope. A failed pair and an emptied fixed scope stay distinct from all-ready. |
| Evaluation case | Stable case ID, local corpus, question type, question, optional seed papers, allowed paper IDs, exact expected passage anchors, expected refusal or answer facts, and possible distractors. Record baseline and pilot evidence, context size, citation and factual outcomes separately. |
