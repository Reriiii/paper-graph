# Tasks for 044

## Setup and foundations
- [x] T001 Freeze holdout in specs/044-answer-reliability/evaluation.md.
- [x] T002 Reproduce failures in crates/notebook/tests/grounding/agentic.rs and crates/notebook/src/agent/panels.rs.

## US1
- [x] T003 [US1] Rank explicit metrics in crates/notebook/src/agent/table.rs.
- [x] T004 [US1] Check calibrated sets in crates/notebook/src/agent/panels.rs.

## US2
- [x] T005 [US2] Combine independently cited results in crates/notebook/src/agent.rs.
- [x] T006 [US2] Verify source-specific comparative proof in crates/notebook/src/agent/table.rs.

## US3 and validation
- [x] T007 [US3] Run frozen cases via Playwright CLI and report in specs/044-answer-reliability/results.vi.md.
- [x] T008 Verify the workspace and update specs/044-answer-reliability/quickstart.md.
- [x] T009 [US1] Reject ambiguous caption placement in crates/extract/src/pdf/layout/banded.rs and check the reprocessed document separately.

- [x] T010 [US2] Reject one-sided answers to explicit selected-paper comparisons in crates/notebook/src/agent/table.rs.
- [ ] T011 [US1] Preserve context across excerpt cuts during review and check saved citations in a diagnostic replay.

T002 precedes implementation. US2 depends on US1. Run US3 after implementation.
