# 046 tasks

## Setup and foundations

- [x] T001 Review specs/045-product-readiness/results.vi.md and the deployment classifier in crates/llm/src/nvidia.rs.

## US1 — Keyword availability

- [x] T002 [US1] Test job ordering and search boundaries in crates/ingest/src/runner.rs and crates/search/tests/search.rs.
- [x] T003 [US1] Move chunking before metadata in crates/ingest/src/pipeline.rs and allow explicit keyword results during enrichment in crates/search/src/hybrid.rs and service.rs.

## US2 — Deployment failure

- [x] T004 [US2] Bound stalled batches, test and share degraded embedding state in crates/web/src/api/health.rs and wire background imports in crates/web/src/server.rs.
- [x] T005 [US2] Verify prepared Auto choices and explain fallback in crates/web/src/pages/ask.rs.

## US3 — Local evidence

- [x] T006 [US3] Cover scoped author count and dynamic selection in crates/notebook/tests/grounding.rs.
- [x] T007 [US3] Resolve the per-turn source and validate the byline in crates/notebook/src/ask.rs and crates/store/src/conversations.rs.

## Validation

- [x] T008 Run cargo xtask check and record isolated Playwright results in specs/046-retrieval-reliability/quickstart.md.

T001 precedes all stories. Each story can be tested independently. T008 follows all three.
