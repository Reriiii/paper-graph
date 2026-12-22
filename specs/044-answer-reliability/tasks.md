# Tasks for 044

## Setup and foundations
- [x] T001 Freeze holdout in specs/044-answer-reliability/evaluation.md.
- [ ] T002 Reproduce failures in crates/notebook/tests/grounding/agentic.rs and crates/notebook/src/agent/panels.rs.

## US1
- [ ] T003 [US1] Rank explicit metrics in crates/notebook/src/agent/table.rs.
- [ ] T004 [US1] Check calibrated sets in crates/notebook/src/agent/panels.rs.

## US2
- [ ] T005 [US2] Combine independently cited results in crates/notebook/src/agent.rs.
- [ ] T006 [US2] Verify source-specific comparative proof in crates/notebook/src/agent/table.rs.

## US3 and validation
- [ ] T007 [US3] Run frozen cases via Playwright CLI and report in specs/044-answer-reliability/results.vi.md.
- [ ] T008 Verify the workspace and update specs/044-answer-reliability/quickstart.md.

T002 precedes implementation. US2 depends on US1. Run US3 after implementation.
