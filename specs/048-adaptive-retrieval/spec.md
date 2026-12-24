# Adaptive retrieval and evidence packing

Branch 048-adaptive-retrieval · 2026-12-24

## User scenarios and testing

### US1 · Find evidence across papers (P1)
With several selected sources, the reader needs a strong semantic match even when it shares no keywords. Preserve candidates from the relevant papers through ranking. Test lexical distractions, duplicate IDs, unavailable reranking and source isolation.

### US2 · Show the relevant passage fragment (P1)
A fact near the end of a long passage must have a chance to enter the first read. Keep the visible evidence traceable and tabular rows intact. Test a late match, an unrelated question, and a row that cannot fit.

### US3 · Predictable Auto selection (P1)
Respect the configured workspace preference and explicit per-turn choices. When a prepared semantic index is unavailable, allow a configured automatic ranker to improve keyword matches. Show the actual selection and selection cost. Test unavailable choices and explicit Off. Keep NVIDIA as the primary reader and reviewer.

## Requirements
- FR-001 Bound candidate admission and the final list, preserve eligibility, graph behavior and selected source restrictions.
- FR-002 Use the same authorized excerpts and prompt budgets, with unchanged review and persistence checks.
- FR-003 Avoid extra generative calls, unapproved indexing, changes to manual choices and additional destinations for private documents.
- FR-004 Measure ranking and the initial context separately with annotated paragraphs and report degraded trials.

## Success criteria
Offline fixtures retain the semantic anchor, an exact late quote and complete rows, and reject unsupported answers. Compare the previous 15-question development sample and a disjoint sample, reporting trade-offs, latency and actual model selection separately. Run the workspace quality gate.

## Assumptions
Use the existing retrieval services, scoped first-turn text chat and existing credentials. Keep the single-paper path where the measurements do not support a change. No model replacement, migration or automatic upload of an unprepared index.
