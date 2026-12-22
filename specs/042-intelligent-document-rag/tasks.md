# Tasks 042

## Setup and foundations
- [ ] T001 Freeze development and independent cases in specs/042-intelligent-document-rag/evaluation.md and establish regressions.
## US1
- [ ] T002 [US1] Test deferred selection in crates/web/tests/ask.rs and implement it in crates/notebook/src/ask.rs and crates/web/src/api/ask.rs.
- [ ] T003 [US1] Record provider selection and activity in crates/domain/src/dto.rs and crates/web/src/pages/ask.rs.
## US2
- [ ] T004 [US2] Bilingual planning and proof checks in crates/notebook/src/agent with crates/notebook/tests/grounding/agentic.rs.
- [ ] T005 [US2] Bounded related evidence, conditional verification and reuse in crates/notebook/src/agent.rs.
## US3
- [ ] T006 [US3] Reuse unchanged named vectors in crates/store/src/passages.rs.
- [ ] T007 [US3] Recover table and visual context, formulas and regions in crates/extract/src/pdf and crates/ingest/src/chunk.rs.
- [ ] T008 [US3] Connect opt-in vision using crates/llm/src and crates/web/src/server.rs, validate routing.
## US4 and integration
- [ ] T009 [US4] Run public Playwright checks, offline and build gates and document results under specs/042-intelligent-document-rag and docs/qa-architecture.md.

## Dependencies
Follow numbered order. T006 and T007 are independent of chat planning. Run validation after integration.
