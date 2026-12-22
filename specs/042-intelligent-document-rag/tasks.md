# Tasks 042

## Setup and foundations
- [x] T001 Freeze development and independent cases in specs/042-intelligent-document-rag/evaluation.md and establish regressions.
## US1
- [x] T002 [US1] Test deferred selection in crates/web/tests/ask.rs and implement it in crates/notebook/src/ask.rs and crates/web/src/api/ask.rs.
- [x] T003 [US1] Record provider selection and activity in crates/domain/src/dto.rs and crates/web/src/pages/ask.rs.
## US2
- [x] T004 [US2] Bilingual planning and proof checks in crates/notebook/src/agent with crates/notebook/tests/grounding/agentic.rs.
- [x] T005 [US2] Bounded related evidence, conditional verification and reuse in crates/notebook/src/agent.rs and crates/web/src/api/health.rs.
## US3
- [x] T006 [US3] Reuse unchanged named vectors in crates/store/src/passages.rs.
- [x] T007 [US3] Recover table and visual context, formulas and regions in crates/extract/src/pdf and crates/ingest/src/chunk.rs.
- [x] T008 [US3] Connect opt-in vision using crates/llm/src and crates/web/src/server.rs, validate routing.
## US4 and integration
- [x] T009 [US4] Run public Playwright checks, offline and build gates and document results under specs/042-intelligent-document-rag and docs/qa-architecture.md.

## Dependencies
Follow numbered order. T006 and T007 are independent of chat planning. Run validation after integration.
