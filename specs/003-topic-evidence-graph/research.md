# Research: Topic Evidence Graph

## R1. Store shared-reference links in the topic graph

**Decision**: Add an undirected automatic `shared_references` kind to the existing connection and override repositories. Apply an additive migration version that rebuilds the two tables with expanded constraints. Keep edge IDs, existing rows, indexes, foreign keys, and layout. Store the overlap count on the edge and keep one current bibliography witness per topic paper and canonical work in a compact projection.

**Rationale**: Existing graph reads, overrides, and transactional rebuilds already operate on typed connections. An indexed witness lookup pages the selected pair without copying raw bibliography text into every edge. The current migration runner applies each migration and schema version in one transaction with foreign keys enabled. Version 1 checks constrain both tables, and neither table currently has inbound foreign keys. [Initial schema](../../crates/store/migrations/0001_init.sql) · [Migration runner](../../crates/store/src/db.rs) · [SQLite schema-change procedure](https://www.sqlite.org/lang_altertable.html#making_other_kinds_of_table_schema_changes) · [rusqlite 0.44.0 transactions](https://docs.rs/rusqlite/latest/rusqlite/struct.Transaction.html)

**Alternatives considered**: Separate edge and override tables would duplicate suppression, graph layout integration, and edge resolution. Rebuilding witnesses on each click would repeatedly scan the topic. Full witness lists in edge JSON would multiply bibliography storage and response size in dense topics.

## R2. Count only evidenced identities and resolve current sources

**Decision**: Normalize DOI, arXiv, and OpenAlex work IDs with the existing domain types and provider validation. Group identifiers across the three namespaces only when the same stored bibliography entry provides the alias link. Exclude a group with competing IDs in a namespace. Count each canonical work once per pair and select the earliest current bibliography entry per paper. Mark graph data for refresh in the same transaction as changes to its inputs. Validate retained evidence against the current paper and reference or passage at read time.

**Rationale**: Stored references have typed identifiers, provenance, and bibliography ordinals. Some entries originate in parsed text and others in provider metadata. The inspector can explain what it matched using both originals. The reference repository can reuse IDs after replacement, and the existing layout check detects missing positions only. A stale reference ID by itself cannot establish evidence. Preserve direct citation context by preferring a duplicate reference with a located passage, then its earliest ordinal. [Reference storage](../../crates/store/src/references.rs) · [Graph rebuild](../../crates/graph/src/connections.rs) · [Graph persistence](../../crates/store/src/connections.rs)

**Alternatives considered**: Title similarity and inferred cross-identifier equivalence can create unsupported exact-match edges. One prioritized ID per row misses valid explicit aliases and can double count duplicates. Starting a graph rebuild from Chat adds layout work to answer latency.

## R3. Reuse navigation, the comparison service, and the citation reader

**Decision**: Keep the current topic graph and track graph focus separately from a two-paper selection. Reuse the graph detail panel, the comparison server function and cell citations, and the existing passage reader. A pair launches Ask with two `paper` query values and a fresh fixed draft. Consume the pair launch after applying it to restored draft state. Keep actual conversation creation on first send and validate both papers on the server.

**Rationale**: The comparator already checks paper readiness and verifies that cell citations belong to the corresponding row. A comparison launched from Graph can use a fixed set of aspects and an evidence view with paper columns. The existing bookmark uses a single query value, and Ask filters unready IDs out of its regular source picker. The pair handoff needs to preserve the original request long enough to reject a partial pair, including when a paper disappears between launch and send. Leptos Router 0.8.17 provides repeated query values, and Leptos 0.8.23 supports dispatching the comparison only after the user activates the action. [Graph page](../../crates/web/src/pages/graph.rs) · [Ask drafts](../../crates/web/src/pages/ask.rs) · [Comparison validation](../../crates/notebook/src/compare.rs) · [Router query parameters](https://docs.rs/leptos_router/latest/leptos_router/params/struct.ParamsMap.html) · [Leptos Action](https://docs.rs/leptos/latest/leptos/prelude/struct.Action.html)

**Alternatives considered**: A second comparison endpoint would duplicate authorization and citation validation. Creating conversations when a link opens would turn graph navigation into persistent writes and leave empty conversations. Using a graph filter as Chat scope would make the set of papers change accidentally.

## R4. Add a bounded retrieval pass behind the existing Chat flow

**Decision**: Build on hybrid retrieval for eligible citation, relationship, and comparison questions. Use an explicit fixed selection or an unambiguous in-scope paper title or identifier to find anchors. Use the persisted active graph to shortlist up to three additional ready papers and inspect valid citing passages, including between two already selected papers. Reuse the query embedding, FTS, and passage eligibility checks. Admit additional passages only with query-specific lexical or semantic evidence. The production default uses baseline retrieval until the evaluation passes.

**Rationale**: The current retriever already enforces topic membership, readiness, non-reference passages, and an optional paper scope. Its current refusal threshold is query-wide, so each extra passage needs its own relevance test. A graph edge or manual note can describe a relationship without supplying answer evidence. Bounded expansion can recover a missing source on cross-paper queries, and fallback preserves the mature path for other questions. [Hybrid retrieval](../../crates/search/src/hybrid.rs) · [Ask service](../../crates/notebook/src/ask.rs) · [SQLite FTS5](https://www.sqlite.org/fts5.html) · [Token-matched GraphRAG study](https://arxiv.org/html/2502.11371v4#A3)

**Alternatives considered**: A corpus-wide knowledge graph or interactive model routing adds cost and may infer unsupported relationships. Graph-only search can drop strong baseline passages. A higher relevance score based solely on edge strength can surface a distractor.

## R5. Evaluate the exact evidence sent to generation

**Decision**: Add an offline held-out topic fixture with at least 12 cases, exact source anchors, allowed paper sets, expected refusals, and facts for review. Compare baseline and pilot with identical inputs and passage and serialized evidence budgets. Use offline tests for deterministic behavior and data integrity, and review representative generated answers for citation support before enabling the pilot by default.

**Rationale**: The existing fixtures use verbatim passage anchors and a deterministic offline embedder. A stub can verify policy, citation resolution, and fallback. It cannot establish that a real model's cited passages support its claims. Score evidence after it is admitted to the actual prompt budget, and record retrieval and answer results separately. [Grounding fixture runner](../../crates/notebook/tests/grounding.rs) · [Answer source construction](../../crates/notebook/src/prompt.rs) · [Grounding evaluation skill](../../.agents/skills/grounding-eval/SKILL.md)

**Alternatives considered**: Tests that score the full candidate set can count passages subsequently left out of the prompt. Unmatched context sizes can confound the effect of graph selection. Automatic citation-marker checks establish source identity, while entailment of a claim requires reviewing the source text.
