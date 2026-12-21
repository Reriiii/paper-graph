# Tasks for BGE and Cohere retrieval

## Setup
- [X] T001 Verify workspace dependencies in Cargo.toml and provider choices in specs/031-bge-cohere-retrieval/research.md.

## Foundation
- [X] T002 Test and implement ModelSettings.bge_cohere and PassageVector.vector from [data-model.md](data-model.md) in crates/domain/src/settings.rs, crates/store/src/embedding.rs, crates/store/src/passages.rs and crates/store/src/db.rs with migration 0004.

## US1 (P1) Scoped retrieval
Verify the selected source wins with a synthetic reranker and invalid responses are rejected.
- [X] T003 [P] [US1] Test and implement Cloudflare and Cohere in crates/llm/src/bge.rs and pricing in crates/llm/src/metered.rs.
- [X] T004 [P] [US1] Test and wire both search paths in crates/search/src/hybrid.rs and crates/search/src/service.rs with matching dimensions in crates/ingest/src/embed.rs.
- [X] T005 [US1] Load settings and credentials in crates/web/src/config.rs and wire the server in crates/web/src/main.rs.

## US2 (P2) Availability
Check model labels independently of live inference.
- [X] T006 [P] [US2] Describe active services in crates/web/src/pages/settings.rs and crates/web/src/api/settings.rs.
- [X] T007 [P] [US2] Document activation and recovery in README.md and docs/configuration.md.

## Validation
- [X] T008 Run the gate and scoped Playwright verification from specs/031-bge-cohere-retrieval/quickstart.md.

## Dependencies and execution order
T001 precedes T002. Develop US1 as the minimum usable change, with T003 and T004 independent before T005. US2 allows T006 and T007 together. Finish with T008.
