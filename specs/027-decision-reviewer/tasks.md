# Decision review tasks

## Setup and foundation
- [x] T001 Verify hosted contract and record specs/027-decision-reviewer/research.md.
- [x] T002 Add validated boolean scores and transport tests in crates/llm/src/nvidia/decision.rs.

## US1 Independent review
- [x] T003 [US1] Add scripted evidence and escalation tests in crates/notebook/tests/grounding/agentic.rs.
- [x] T004 [US1] Route validated proposals and log scores in crates/notebook/src/agent.rs.

## US2 Reproducible comparison
- [x] T005 [US2] Wire isolated mode and checkpoints in crates/notebook/examples/agentic_eval.rs.
- [x] T006 [US2] Compare paired predictions and usage in specs/027-decision-reviewer/results.md.

## Verification
- [x] T007 Check safety, formatting, Clippy and workspace tests.

Execute in order. T006 and T007 can overlap once the evaluation binary is built.
US1 can be tested offline. US2 requires the explicit live command in quickstart.md.
