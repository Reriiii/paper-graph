# Tasks

## Setup and foundations
- [x] T001 Freeze dev selection in quickstart.md and separate public data in ignored storage.
- [x] T002 Add split and checkpoint validation to agentic_eval and agentic_score.

## US1 — citation projection
- [x] T003 [US1] Test Unicode, refusal, stale IDs and overlap in the shared example module.
- [x] T004 [US1] Project published spans in both examples and replay four archived shards.

## US2 — reader comparison
- [x] T005 [US2] Test matching and exclusion of ambiguous and unavailable paragraphs.
- [x] T006 [US2] Isolate fixed reader contexts in notebook diagnostics and test tool isolation.
- [x] T007 [US2] Run public development smoke and record paired outcomes and eligibility. Hybrid failed at indexing. See results.md.

## US3 — progress
- [x] T008 [US3] Record sanitized per-attempt results in agentic_eval.
- [x] T009 [US3] Test and distinguish candidate counts from delivered evidence in the agent.

## Verification
- [x] T010 Run offline workspace gates and document limitations and reproduction commands.

## Dependencies & Execution Order

T002 precedes US2. US1 replay and US3 tool tests can run independently. Run T007 after T008. Require T010 before publication.
