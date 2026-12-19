# NVIDIA performance
## Setup
- [x] T001 Confirm the public diagnostic and serving contracts in research.md.
## Foundation and US1
- [x] T002 [US1] Add privacy and concurrency tests in crates/llm/src/timing.rs.
- [x] T003 [US1] Record request and phase statistics in crates/llm/src/nvidia.rs and crates/notebook/src/agent.rs.
## US2
- [x] T004 [US2] Test and implement scoped query reuse in crates/llm/src/nvidia.rs.
- [x] T005 [US2] Verify bounded optional remote work and fallback in crates/search/src/hybrid.rs.
## US3
- [x] T006 [US3] Compare isolated modes in crates/notebook/examples/agentic_eval.rs and document results in results.md.
## Closeout
- [x] T007 Run gates and record reproduction in quickstart.md.
T001 precedes T002 and T003. Implement the diagnostic before selecting faster defaults. Run T007 last.
