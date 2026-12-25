# Tasks · 052
## Setup
- [x] T001 Inspect existing observer, chat projection and example scorer.
## US1 · Diagnose
- [x] T002 [US1] Add synthetic coverage and projection regressions in crates/notebook/examples/agentic_eval.
- [x] T003 [US1] Capture ordered reranking, fitted windows and terminal decisions in crates/search/src/hybrid.rs and crates/notebook/src/agent.rs.
- [x] T004 [US1] Classify observed losses, raw/trimmed scores and timeouts in crates/notebook/examples/agentic_eval/chat.rs.
## US2 · Visual sources
- [x] T005 [US2] Test missing, unsafe and valid images and transcript-backed citations in crates/notebook/examples/agentic_eval.
- [x] T006 [US2] Attach scoped dev sources and project visual evidence in chat.rs and images.rs.
## US3 · Compare
- [x] T007 [US3] Test duplicate/mismatched IDs and paired denominators in agentic_eval.
- [x] T008 [US3] Add offline comparison of saved runs to agentic_eval.rs.
## Validation
- [x] T009 Document usage, run offline quality gates and verify clean commits.
Dependencies: T001 → US1 → US2 → US3 → T009. Stories share the runner.
