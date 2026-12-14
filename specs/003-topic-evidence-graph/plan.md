# Implementation Plan: Topic Evidence Graph

**Branch**: `003-topic-evidence-graph` | **Date**: 2026-12-14 | **Spec**: [spec.md](./spec.md)

**Input**: [Topic Evidence Graph specification](./spec.md)

## Summary

Extend the existing topic graph with an inspectable shared-reference relationship and a passage-backed inspector for the current link types. Let users compare any two ready topic papers or launch a fixed-scope Chat from the graph. Add an opt-in, one-hop retrieval variant and compare it with current hybrid retrieval before deciding on default activation.

Deliver the inspector and shared-reference links first, then the two-paper actions. Treat graph-assisted retrieval as the third slice, following the evaluation criteria in the spec.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024, with Rust/WASM for browser hydration.

**Primary Dependencies**: Existing Leptos 0.8.23, Leptos Router 0.8.17, Axum 0.8.9, rusqlite 0.44.0 with bundled SQLite and FTS5, and Serde. Reuse the current model and embedding traits. The selected design introduces zero dependencies.

**Storage**: Local SQLite workspace, with a versioned connection migration and a topic-scoped bibliography witness projection. Source passages, graph positions, conversation scopes, and answer citations use their existing stores.

**Testing**: Cargo workspace tests with deterministic fixtures and stubs, an in-process server suite, a keyboard and pointer browser walkthrough, and a separate matched-budget evidence evaluation. [Validation guide](./quickstart.md)

**Target Platform**: Existing local Axum server and hydrated browser UI, including narrow layouts and keyboard navigation.

**Project Type**: Rust workspace for a local-first research web app.

**Performance Goals**: Keep the existing goal of an interactive graph within 3 seconds for 100 papers. Measure a dense fixture with multiple relationship kinds and page evidence by selected edge. Preserve the existing passage cap and use one query embedding per Ask turn. Compare pilot and baseline latency under the same context budget.

**Constraints**: Topic and conversation scope constrain every source read. Consider at most three additional ready papers and admit only relevant passages. Inspector actions use current data and return explicit evidence gaps. The default pilot switch starts off.

**Scale/Scope**: Papers already in a topic, their stored bibliography and passages, the existing graph and comparison UI, and grounded Chat.

## Constitution Check

*Pre-research gate: pass. Post-design gate: pass.*

| Principle | Pre-research boundary | Post-design verification |
|---|---|---|
| I. Rust only | Stay within the existing Rust workspace. | Graph, migration, ranking, API, and UI changes use the current Rust app and its SQLite migrations. Zero dependency additions or native exceptions. |
| II. Grounded, cited answers | Require stored passage evidence for generated claims. | Explicit edge provenance, row-owned comparison citations, current-source validation, and grounded fallback preserve the evidence chain. |
| III. Untrusted sources | Treat reference strings, passages, and annotations as data. | The contracts use typed local IDs, bounded evidence reads, escaped source text, and server-side scope checks. Source content is passed through the existing delimited data block. |
| IV. Test-backed changes | Cover each story offline under workspace tests. | Migration and graph lifecycle, scoped pair actions, and grounded retrieval have assigned fixture checks. The release evaluation separates deterministic tests from a manual review of generated answers. |
| V. Modular workspace | Use the existing crate boundaries. | `store` owns data, `graph` builds edges, `search` ranks passages, `notebook` owns Chat and comparison, and `web` exposes them. The design adds no crate dependency cycle or service. |

## Project Structure

### Documentation (this feature)

```text
specs/003-topic-evidence-graph/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── contracts/
│   └── topic-graph.md
├── quickstart.md
└── checklists/
    └── requirements.md
```

### Source Code (repository root)

```text
crates/
├── domain/src/           # Graph evidence, pair input, and pilot configuration types
├── store/
│   ├── migrations/       # Constraint upgrade and bibliography witness projection
│   └── src/              # Evidence freshness, scoped reads, and graph persistence
├── graph/src/            # Exact shared-reference grouping and graph rebuild
├── search/src/           # Baseline and bounded candidate passage ranking
├── notebook/src/         # Scoped pair validation, comparison, and answer assembly
├── notebook/tests/       # Held-out retrieval and citation regressions
└── web/
    ├── src/api/          # Existing graph, comparison, and Ask entry points
    ├── src/components/   # Graph SVG, comparison, and citation components
    ├── src/pages/        # Topic graph and source-scoped Ask interaction
    └── tests/            # In-process routes and isolated browser fixture
fixtures/
├── graph/               # Typed relationships and migration inputs
└── grounding/           # Synthetic papers and expected passage anchors
```

**Structure Decision**: Reuse the existing graph connection transaction, local SQLite worker, hybrid retriever, comparison service, and Chat scope model. The local candidate read belongs to `store` and can be consumed by `search` without a dependency on `graph` or `web`. The graph only publishes bibliography witness and relationship data.

### Traceability

| Story | Requirements | Outcomes | Verification |
|---|---|---|---|
| Inspect graph evidence | FR-001 through FR-007, FR-014 | SC-001, SC-002 | Upgrade and graph fixtures, reference replacement and stale-ID regressions, keyboard passage navigation, and suppressed-edge restoration |
| Compare and start scoped Chat | FR-006, FR-008 through FR-010, FR-014 | SC-003 | Comparison cell ownership, exact two-paper handoff, readiness races, missing evidence, and legacy route coverage |
| Evaluate graph-assisted Chat | FR-011 through FR-014 | SC-004, SC-005 | Matched-budget topic fixture, distractor and scoped-refusal cases, live source validation, and manual citation support review |

### Phase 0 and Phase 1 outputs

- [Research decisions](./research.md)
- [Data model and migration boundaries](./data-model.md)
- [UI, server-function, and retrieval contracts](./contracts/topic-graph.md)
- [Quickstart and release validation](./quickstart.md)

## Complexity Tracking

No constitution exceptions.
