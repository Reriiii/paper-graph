# NVIDIA grounded QA
## Setup
- [x] T001 Confirm endpoint contracts and SDK constraints in research.md.
## US1
- [ ] T002 [US1] Implement tested NVIDIA transport in crates/llm/src/nvidia.rs.
- [ ] T003 [US1] Route named embeddings and rerank in crates/search/src/hybrid.rs and crates/domain/src/settings.rs.
## US2
- [ ] T004 [US2] Add regression cases and update prompts, progress and review in crates/notebook/src/agent.rs.
## US3
- [ ] T005 [US3] Extend crates/notebook/examples/agentic_eval.rs and run public evaluation.
## Integration
- [ ] T006 [US1] Wire app config, model selection and indexing in crates/web/src/main.rs.
- [ ] T007 Run Rust gates, verify scope and record comparison in results.md.

T002 precedes T003. T004 can run alongside transport work. T005 and T006
depend on both. Complete T007 last.
