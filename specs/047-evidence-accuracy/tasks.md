# 047 tasks

## Setup
- [x] T001 Inspect 045 public cases, consent and data limits in crates/web/src/server.rs.

## US1
- [x] T002 [US1] Add attribution and prior-work cases in crates/notebook/tests/grounding/agentic.rs.
- [x] T003 [US1] Rank and validate dataset evidence in crates/notebook/src/agent.rs and agent/evidence.rs.

## US2
- [x] T004 [US2] Test and recover paired panel rows in crates/extract/src/pdf/layout.rs and layout/numeric.rs.
- [x] T005 [US2] Compute and cite complete gains in crates/notebook/src/agent/table.rs.

## US3
- [x] T006 [US3] Identify chart targets, validate observations and test uncertainty in crates/notebook/src/visual.rs.
- [x] T007 [US3] Route visual checks via crates/notebook/src/ask.rs, crates/domain/src/dto.rs and crates/web/src/pages/ask.rs.

## Validation
- [x] T008 Run cargo xtask check and record Playwright results in specs/047-evidence-accuracy/quickstart.md.

T001 precedes the three independent stories. Tests accompany each story. T008 follows all implementation.
