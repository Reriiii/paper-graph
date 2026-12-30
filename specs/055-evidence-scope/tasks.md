# Implementation tasks

## Setup and foundations
- [x] T001 Trace scope, proof and timing through crates/notebook/src/agent.rs and ask/review.rs.
- [x] T002 Generate test sources with cargo xtask fixtures and add synthetic cases under fixtures/grounding/agentic.

## US1 · Conditions
- [x] T003 [US1] Reproduce wrongly accepted claims in crates/notebook/tests/grounding/agentic.rs and src/ask/review.rs.
- [x] T004 [US1] Share a condition check across both review paths and clarify instructions in crates/notebook/src/agent.rs.

## US2 · Evidence recovery
- [x] T005 [US2] Reproduce a missed fact and add refusal controls in crates/notebook/tests/grounding/agentic.rs.
- [x] T006 [US2] Prioritize new evidence and bound retries in crates/notebook/src/agent/evidence.rs and agent.rs.

## Verification
- [x] T007 Run offline gate and record findings and limits in specs/055-evidence-scope/results.vi.md.

T001 and T002 precede both stories. The stories can be tested independently. Run T007 after both.
