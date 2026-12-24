# 048 tasks

## Setup and baseline
- [ ] T001 Check fixtures and isolated QASPER baseline, using data/ for ignored artifacts.

## US1
- [ ] T002 [US1] Reproduce truncated semantic anchors in crates/search/src/hybrid.rs.
- [ ] T003 [US1] Implement bounded candidate protection and paper-aware final selection there.

## US2
- [ ] T004 [US2] Test clipped evidence and grouped rows in crates/notebook/tests/grounding/agentic.rs.
- [ ] T005 [US2] Prioritize relevant excerpts in crates/notebook/src/agent/evidence.rs and agent.rs.

## US3
- [ ] T006 [US3] Test and implement opted-in automatic routing in crates/web/src/api/health.rs and ask.rs.
- [ ] T007 [US3] Update chat activity, picker and docs/configuration.md to match.

## Validation
- [ ] T008 Compare paired QASPER results and record limitations under specs/048-adaptive-retrieval/.
- [ ] T009 Run cargo xtask check, Playwright and final diff review.

T001 precedes all stories. Each story has independent fixtures. T008 and T009 follow the combined changes.
