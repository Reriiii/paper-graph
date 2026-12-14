---

description: "Dependency-ordered implementation tasks for the Topic Evidence Graph"
---

# Tasks: Topic Evidence Graph

**Input**: Design documents from `specs/003-topic-evidence-graph/`.

**Prerequisites**: [Plan](./plan.md), [specification](./spec.md), [research](./research.md), [data model](./data-model.md), [contracts](./contracts/topic-graph.md), and [validation guide](./quickstart.md).

**Tests**: The constitution and feature acceptance criteria require offline migration, graph, API, and grounding tests. Browser walkthroughs and the matched-budget release review add separate evidence.

## Format

`- [ ] Tnnn [P?] [USn?] Description with file path`

- `[P]` marks tasks with separate files that can proceed together after their listed prerequisites.
- `[USn]` identifies a user story. Task paths are relative to the repository root. Design links resolve relative to this document.
- Run targeted tests before implementing the associated behavior and after integrating it. Record why a test is red rather than counting a build failure as proof of the intended regression.

## Phase 1: Setup (Shared Infrastructure)

- [ ] T001 Verify the pinned toolchain in `rust-toolchain.toml`. Establish a pre-change baseline for `crates/web/tests/graph.rs`, `crates/web/tests/ask.rs`, and `crates/notebook/tests/grounding.rs` with `cargo test -p paper-graph --features ssr --test graph --test ask` and `cargo test -p notebook --test grounding`.

## Phase 2: Foundational (Blocking Prerequisites)

- [ ] T002 Add the migration regression in `crates/store/src/db.rs`. Open a v1 database with existing edge IDs, evidence, overrides, and layout pins, then verify the upgraded and fresh schema and foreign-key integrity.
- [ ] T003 Extend the shared graph DTOs and serialization tests in `crates/domain/src/enums.rs` and `crates/domain/src/dto.rs` for shared references, the scoped edge identity, total work count, and paged bibliography witness DTOs. Apply [`Paper connection.Identity`, `Paper connection.Kind`, `Paper connection.Direction`, and `Paper connection.Evidence` in data-model.md](./data-model.md#paper-connection).
- [ ] T004 Add and register `crates/store/migrations/0002_topic_evidence_graph.sql` in `crates/store/src/db.rs`. Copy the existing graph records and preserve IDs and indexes. Define the new connection constraints, witness projection, and initial refresh state as specified by [`Paper connection.Identity`, `Paper connection.Kind`, `Paper connection.Direction`, `Paper connection.Evidence`, `Paper connection.Visibility`, and `Paper connection.Layout` in data-model.md](./data-model.md#paper-connection), [`topic_reference_work.topic_id`, `topic_reference_work.paper_id`, `topic_reference_work.work_key`, and `topic_reference_work.reference_id` in data-model.md](./data-model.md#shared-work-and-bibliography-witnesses), and [`Topic.graph_refresh_flag` in data-model.md](./data-model.md#topic-and-paper-membership). Run T002.
- [ ] T005 Set graph refresh state transactionally with changes to topic memberships, graph-relevant paper metadata or readiness, and replacement reference and passage batches in `crates/store/src/topics.rs`, `crates/store/src/papers.rs`, `crates/store/src/references.rs`, and `crates/store/src/passages.rs`. Cover rollback and changes to a paper shared by several topics. Follow [`Topic.topic_paper` and `Topic.graph_refresh_flag` in data-model.md](./data-model.md#topic-and-paper-membership).
- [ ] T006 Extend the existing scoped paper and passage reads in `crates/store/src/papers.rs` and `crates/store/src/passages.rs` to validate eligible live body sources and current citation identity. Keep this reusable across connection evidence, comparisons, and Ask. Verify [`Paper.status`, `Paper.body_passages`, `Topic.TopicId`, and `Paper.PaperId` in data-model.md](./data-model.md#topic-and-paper-membership) and [`CitationView.paper_id`, `CitationView.passage_id`, `CitationView.page`, and `CitationView.quote` in data-model.md](./data-model.md#connection-and-answer-evidence-freshness).

**Checkpoint**: The migration, current-evidence checks, and refresh state support the existing and upgraded workspace.

## Phase 3: User Story 1 - Inspect why papers are connected (Priority: P1) — MVP

**Goal**: Make each topic relationship distinguishable and inspectable, including evidence for exact shared references.

**Independent test**: Open a synthetic topic, inspect the four edge types, verify reference pairs and the citing passage, and check that visibility and pins persist after refresh. Open a citing passage with at most three control activations by keyboard.

### Tests for User Story 1

- [ ] T007 [P] [US1] Add graph and persistence cases in `crates/graph/tests/connections.rs` and `fixtures/graph/transformers/expected.toml`. Cover duplicates, explicit aliases, ambiguity, multiple relationship kinds, preference for a located direct citation, dirty refresh, and preservation of applicable manual links, overrides, and pins.
- [ ] T008 [P] [US1] Add route and server-function contract tests in `crates/web/tests/graph.rs` for topic graph rendering, graph filtering, scoped detail and stale edge IDs, bibliography page limits and order, hidden states and restoration, and citation links.

### Implementation for User Story 1

- [ ] T009 [US1] Build deterministic exact-identifier groups and shared-work counts in `crates/graph/src/shared_references.rs` and register the module in `crates/graph/src/lib.rs`. Resolve co-occurring aliases, reject ambiguous groups, and pick representative bibliography witnesses using [`Shared work.work_key` and `topic_reference_work.reference_id` in data-model.md](./data-model.md#shared-work-and-bibliography-witnesses).
- [ ] T010 [US1] Persist and page the witness projection, extend graph overrides to the new kind, and validate the scoped edge tuple and current evidence in `crates/store/src/connections.rs`. Cover [`topic_reference_work.topic_id`, `topic_reference_work.paper_id`, `topic_reference_work.work_key`, `topic_reference_work.reference_id`, `Bibliography witness.ordinal`, and `Bibliography witness.source` in data-model.md](./data-model.md#shared-work-and-bibliography-witnesses), [`Paper connection.Identity`, `Paper connection.Evidence`, and `Paper connection.Visibility` in data-model.md](./data-model.md#paper-connection), and [`ConnectionEvidence.Cites.reference_id`, `ConnectionEvidence.Cites.citing_passage_id`, `ConnectionEvidence.Cites.citing_sentence`, `ConnectionEvidence.Similar.description`, and `ConnectionEvidence.Similar.cited_passage_ids` in data-model.md](./data-model.md#connection-and-answer-evidence-freshness).
- [ ] T011 [US1] Integrate the witnesses and shared edges into rebuild in `crates/graph/src/connections.rs`. Prefer usable citation context on duplicate entries, apply one spring per visible endpoint pair, and clear refresh state only with the completed transaction. Apply [`Paper connection.Direction` and `Paper connection.Layout` in data-model.md](./data-model.md#paper-connection) and [`Topic.graph_refresh_flag` in data-model.md](./data-model.md#topic-and-paper-membership).
- [ ] T012 [US1] Extend graph reads and overrides and add the scoped `get_shared_references` function in `crates/web/src/api/graph.rs`. Keep the legacy ID-only detail path, check expected edge identity for the inspector, and return explicit evidence gaps. Retain metered similarity explanations through `crates/notebook/src/link_description.rs` with a current-source check before displaying or caching generated text.
- [ ] T013 [US1] Connect paper and edge focus to the grouped neighbor list and inspector in `crates/web/src/pages/graph.rs`. Render provenance, citation locations, paged witness pairs, annotations, and unavailable evidence. Preserve the existing filters, stricter neighbor view, and manual link controls.
- [ ] T014 [US1] Render distinct parallel edges and selection highlights in `crates/web/src/components/graph_svg.rs` and `crates/web/style/main.css`. Support Enter, Space, and visible focus alongside native relationship buttons. Keep the overview clear action and existing pin and viewport controls.
- [ ] T015 [US1] Extend the isolated topic in `crates/web/tests/browser_workflows.rs` and walk through SC-001 and SC-002 using `specs/003-topic-evidence-graph/quickstart.md`. Run T007 and T008 against the integrated feature.

**Checkpoint**: The topic graph can ship independently of the comparison and retrieval pilot.

## Phase 4: User Story 2 - Compare two papers and ask Chat (Priority: P2)

**Goal**: Compare any two ready topic papers using cited passages, or open a new draft with exactly that pair selected.

**Independent test**: Compare a ready pair without a graph edge, follow citations from both papers, then launch a fresh Chat over the pair. Repeat after one paper becomes unavailable and verify the action explains the failure.

### Tests for User Story 2

- [ ] T016 [P] [US2] Add comparison contract and validation cases in `crates/web/tests/notes.rs` and `crates/notebook/tests/analysis.rs` for row-owned citations, missing cells, study conditions, provider failure, and cross-topic or unready pair rejection.
- [ ] T017 [P] [US2] Add pair launch and first-send contract tests in `crates/web/tests/ask.rs` and `crates/web/tests/workspace.rs`. Include a repeated pair, the one-paper bookmark, partial readiness, duplicate or wrong-topic IDs, matching first-send scope, and no stored turn for rejected input.

### Implementation for User Story 2

- [ ] T018 [P] [US2] Extend current compare validation in `crates/notebook/src/compare.rs` and its server function in `crates/web/src/api/notes.rs` to identify the unavailable paper and revalidate evidence at completion. Use [`Graph comparison.rows`, `Graph comparison.aspects`, `Graph comparison.cells`, and `Cell.Cited.citations` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases) and [`CitationView.paper_id`, `CitationView.passage_id`, `CitationView.page`, and `CitationView.quote` in data-model.md](./data-model.md#connection-and-answer-evidence-freshness).
- [ ] T019 [P] [US2] Enforce the optional first-send `graph_pair` assertion in `crates/web/src/api/ask.rs` and `crates/store/src/conversations.rs`. Check the exact pair before a model call and recheck current eligibility in the transaction that creates the conversation. Apply [`Graph pair.paper_ids`, `Chat scope.mode`, and `Chat scope.paper_ids` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases) while preserving the ordinary Ask request path.
- [ ] T020 [P] [US2] Add the independent topic picker, connection-endpoint shortcuts, and on-demand graph comparison in `crates/web/src/pages/graph.rs` and `crates/web/src/components/comparison_table.rs`. Keep eligible papers selectable across display filters and tie the result to the active pair. Render paper columns with the existing citation reader and unavailable cell states. Apply [`Graph pair.paper_ids`, `Graph pair.selection state`, `Graph comparison.rows`, `Graph comparison.aspects`, and `Graph comparison.cells` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases).
- [ ] T021 [P] [US2] Consume the two-paper query once after draft restoration in `crates/web/src/pages/ask.rs`. Show both selected sources before Send, send the exact initial assertion, and retain a failed fixed selection if either paper becomes unavailable. Apply [`Graph pair.paper_ids`, `Chat scope.mode`, `Chat scope.paper_ids`, and `Chat scope.one-shot launch` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases).
- [ ] T022 [US2] Extend `crates/web/tests/browser_workflows.rs` to exercise the unlinked pair, repeated launch, provider failure, unavailable source, and both paper citations. Run T016 and T017 and verify SC-003 with `specs/003-topic-evidence-graph/quickstart.md`.

**Checkpoint**: Comparison and scoped Chat work on their own, with the bibliography graph and existing Notes and Ask flows usable.

## Phase 5: User Story 3 - Retrieve evidence using topic connections (Priority: P3)

**Goal**: Recover useful local passages using one-hop links under the same evidence budget, with baseline retrieval as the shipped default until evaluation passes.

**Independent test**: Run a fixed set of at least 12 held-out questions with the pilot switched off and on. Compare actually admitted passages and refusals and verify that every cited passage resolves within the permitted scope.

### Tests and fixtures for User Story 3

- [ ] T023 [P] [US3] Add the held-out manifest at `fixtures/grounding/topic-evidence-graph/cases.toml` and synthetic papers under `fixtures/grounding/topic-evidence-graph/sources/` in `origin.md`, `follow-up.md`, `distractor.md`, and `out-of-scope.md`. Use [`Evaluation case.id`, `Evaluation case.corpus`, `Evaluation case.question_type`, `Evaluation case.question`, `Evaluation case.seed_papers`, `Evaluation case.allowed_paper_ids`, `Evaluation case.expected_passage_anchors`, `Evaluation case.expected_refusal`, `Evaluation case.answer_facts`, and `Evaluation case.distractors` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases).
- [ ] T024 [P] [US3] Add Ask stream and app settings contracts in `crates/web/tests/ask.rs` and `crates/web/tests/settings.rs` for optional pilot settings, graph absence, buffered validation, rejected wrong-scope citations, and unchanged baseline response behavior.
- [ ] T025 [US3] Extend `crates/notebook/tests/grounding.rs` for paired offline runs over the held-out manifest. Test current topic and fixed scopes, suppressed edges, a high-similarity distractor, per-claim evidence, empty graph fallback, and one-sided or insufficient evidence. Check passage identity and matching budget before counting recovered anchors.

### Implementation for User Story 3

- [ ] T026 [P] [US3] Add the opt-in `graph.assisted_chat` setting and its disabled default in `crates/domain/src/settings.rs` and `crates/web/src/config.rs`. Cover missing, true, and false settings.
- [ ] T027 [P] [US3] Add a local active-neighbor and citing-passage lookup in `crates/store/src/connections.rs`. Read in the current topic snapshot, enforce ready conversation scope on both endpoints, and skip stale, hidden, and removed links. Use [`Paper connection.Identity`, `Paper connection.Visibility`, and `Paper connection.Evidence` in data-model.md](./data-model.md#paper-connection), [`Topic.graph_refresh_flag` in data-model.md](./data-model.md#topic-and-paper-membership), and [`Chat scope.mode` and `Chat scope.paper_ids` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases).
- [ ] T028 [US3] Extend baseline ranking in `crates/search/src/hybrid.rs` with a one-hop candidate pass per the [retrieval contract](./contracts/topic-graph.md#graph-assisted-chat-retrieval). Reuse the query embedding and evidence budget, require passage-level relevance, deduplicate results, and preserve the best baseline hit on expansion.
- [ ] T029 [US3] Route eligible relation and comparison questions from `crates/notebook/src/ask.rs` into the pilot. Resolve current scope first, derive explicit or unambiguous in-scope anchors, and return baseline results when the pilot cannot contribute. Apply [`Chat scope.mode` and `Chat scope.paper_ids` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases).
- [ ] T030 [US3] Buffer pilot draft text and recheck evidence before completing and saving the answer in `crates/notebook/src/ask.rs`, `crates/notebook/src/prompt.rs`, and `crates/notebook/src/validate.rs`. Preserve progress events and source data delimiters. Apply [`CitationView.paper_id`, `CitationView.passage_id`, `CitationView.page`, and `CitationView.quote` in data-model.md](./data-model.md#connection-and-answer-evidence-freshness) and surface explicit evidence gaps and refusal.
- [ ] T031 [US3] Run T024 and T025 and document the release evaluation and default activation decision in `specs/003-topic-evidence-graph/reviews/retrieval-eval.md`. Record paired evidence, payload sizes, timings, refusals, factual accuracy, and manual citation support per [`Evaluation case.baseline evidence`, `Evaluation case.pilot evidence`, `Evaluation case.context size`, `Evaluation case.citation outcomes`, and `Evaluation case.factual outcomes` in data-model.md](./data-model.md#comparison-chat-scope-and-evaluation-cases). Leave the pilot opt-in if either SC-004 or SC-005 is unmet or the representative answer review is pending.

**Checkpoint**: The pilot is explicitly selectable and measurable. The recorded evaluation controls any switch to default activation.

## Phase 6: Polish & Cross-Cutting Concerns

- [ ] T032 [P] Measure dense 100-paper graph rebuild and evidence paging with `crates/graph/tests/perf.rs` and `crates/web/tests/graph.rs`. Record the graph timing and browser responsiveness in `specs/003-topic-evidence-graph/quickstart.md` against the plan's performance goal.
- [ ] T033 [P] Review evidence parsing, prompt construction, and display under `.agents/skills/ingestion-safety-review/SKILL.md` in `crates/store/src/connections.rs`, `crates/notebook/src/prompt.rs`, and `crates/web/src/pages/graph.rs`. Record findings in `specs/003-topic-evidence-graph/reviews/evidence-safety.md` and resolve failures before the quality gate.
- [ ] T034 Run the Rust quality gate in `.agents/skills/rust-quality-gate/SKILL.md` and the WebAssembly and server checks through `xtask/src/main.rs`. Collect required validation results in `specs/003-topic-evidence-graph/quickstart.md`.

## Dependencies & Execution Order

### Phase Dependencies

- Phase 1 → Phase 2 → US1 → US2 → US3 → final verification.
- **US1** depends on the typed graph and migration foundation. It provides a complete MVP.
- **US2** depends on the source-eligibility foundation. Its service and route tests use a two-paper fixture without computed edges. The graph actions integrate after T013 and T014.
- **US3** depends on fresh graph snapshots and fixed-scope rules. The retrieval harness can exercise those contracts independently of the graph UI.
- Final performance and safety checks follow feature integration and precede T034.

### Within Each User Story

- Complete the story's contract and fixture tests before implementing their target behavior.
- **US1**: T009 and T010 precede T011. T011 precedes T012. T013 and T014 complete UI integration before T015.
- **US2**: T018 and T019 precede T020 and T021. T022 exercises both paths after their integration.
- **US3**: T023 precedes T025. T026 and T027 precede T028 and T029. T030 completes stream validation before T031.

### Parallel Opportunities

- **US1**: T007 and T008 cover different graph and HTTP test files.
- **US2**: T016 and T017 cover separate comparison and Ask suites. T018 and T019 can run together after those tests. T020 and T021 can run together once their separate server paths exist.
- **US3**: T023 and T024 can run together. T026 and T027 can run together once the test contracts are in place.
- **Final checks**: T032 and T033 can run together once all stories are integrated. Complete any changes from those reviews before T034.

## Implementation Strategy

### MVP First (User Story 1 Only)

Complete the foundation and US1 through T015. Demonstrate keyboard access to a citing passage, inspect exact shared references, and verify that suppression and pins survive refresh.

### Incremental Delivery

1. Verify the topic graph and evidence inspector independently.
2. Add the two-paper comparison and exact-scope Chat launch, then repeat the graph checks.
3. Add and evaluate the retrieval pilot under the same evidence budget as baseline. Use SC-004 and SC-005 to decide whether default activation is justified.
4. Complete performance, safety, and Rust workspace verification.

### Parallel Team Strategy

Use the independent task groups above and hand off any changed contract before tasks consume it. Schedule graph-page and shared server changes serially where two stories touch the same files.

## Notes

Each story has its own acceptance check. The retrieval review separates deterministic fixture results from manual review of comparable generated answers. These tasks use the existing Rust workspace and repositories.
