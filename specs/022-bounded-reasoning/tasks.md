# Tasks

## Setup

- [x] T001 Record the design and transaction contract in specs/022-bounded-reasoning/plan.md.
- [x] T002 Inspect the current issue paths in crates/notebook/src/ask.rs and crates/search/src/hybrid.rs.

## US1 — Publication

- [x] T003 [US1] Reproduce draft leakage in crates/notebook/tests/analysis.rs.
- [x] T004 [US1] Consolidate validation and publication in crates/notebook/src/ask.rs.

## US2 — Rate comparison

- [x] T005 [US2] Add signed and incompatible comparison fixtures in fixtures/grounding/rates and crates/notebook/tests/grounding.rs.
- [x] T006 [US2] Bind witnesses and execute checked comparisons in crates/notebook/src/reasoning.rs.

## US3 — Recovery

- [x] T007 [US3] Verify missing operand recovery and isolation in crates/notebook/tests/grounding.rs.
- [x] T008 [US3] Enforce a shared turn allowance in crates/notebook/src/ask.rs and scoped search in crates/search/src/hybrid/adaptive.rs.

## US4 — Scans

- [x] T009 [US4] Exercise scan-only and mixed selections in crates/notebook/tests/grounding.rs.
- [x] T010 [US4] Detect unsearchable scans in crates/search/src/hybrid.rs and surface the limitation in crates/notebook/src/ask.rs.

## US5 — Literal results

- [x] T011 [US5] Cover altered and truncated fragments in crates/notebook/src/validate.rs.
- [x] T012 [US5] Verify complete spans in crates/notebook/src/validate/quantity.rs.

## US6 — Direct role checks and analysis evidence

- [x] T014 [US6] Exercise unrelated names and exact role quotes in fixtures/grounding/answer-scope and validate them in crates/notebook/src/validate/scope.rs.
- [x] T015 [US4] Exclude image placeholders from broad analysis in crates/notebook/src/ask.rs and test mixed selections.

## Acceptance

- [x] T013 Run offline and integration checks and record outcomes in specs/022-bounded-reasoning/results.md.

US1 precedes general publication. US3 builds on US2. US4 can be checked independently.

## Extended implementation

- [x] T016 [US7] Bound a single-paper ordered scan in crates/search/src/hybrid.rs.
- [x] T017 [US7] Verify continuous ranges and numbered records in crates/notebook/src/collection.rs with fixture controls.
- [x] T018 [US8] Bind table fields and checked operations to original source excerpts in crates/notebook/src/collection.
- [x] T019 [US8] Export verified short values from the same result as chat in crates/notebook/examples/mmlong_eval.rs.
- [x] T020 [US9] Bound turns and context usage in crates/notebook/src/ask.rs and crates/notebook/src/prompt.rs.
- [x] T021 [US10] Audit and enforce source identity at publication in crates/store/src/conversations.rs.
- [x] T022 Record regression checks and evaluation in specs/022-bounded-reasoning/results.md.
- [x] T023 [US11] Resolve single-page image questions in crates/notebook/src/ask.rs with ambiguity tests.
- [x] T024 [US11] Require numerical evidence and bounded generation in crates/notebook/src/compare.rs.
- [x] T025 [US12] Verify numbered procedures across adjacent passages in crates/notebook/src/collection.rs and crates/notebook/src/procedure.rs.
- [x] T026 [US12] Verify separate headings and compact ordinals in crates/notebook/src/procedure.rs.
- [x] T027 [US13] Exercise concurrent chat renders on one runtime in crates/web/tests/ask.rs.
- [x] T028 [US14] Capture a paired scientific paper sample and define citation checks.
- [x] T029 [US14] Test and improve claim evidence selection in crates/notebook/src/validate.
- [x] T030 [US14] Compare frozen outputs, run engineering checks and record limitations.
