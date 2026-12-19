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

## US4 · Adaptive verification experiment
- [x] T008 [US4] Add failing tests for empty content, reviewer decisions and safe escalation in crates/notebook/tests/grounding/agentic.rs.
- [x] T009 [US4] Wire the opt-in assessment and safe handoff in crates/notebook/src/agent.rs and examples/agentic_eval.rs.
- [ ] T010 [US4] Compare fixed cohorts and report outcomes and gates in adaptive2.md.
- [x] T011 [US4] Test a single isolated synthesis repair with independent review.
