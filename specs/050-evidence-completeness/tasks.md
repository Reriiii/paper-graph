# 050 tasks
## Setup
- [x] T001 Review 049 failures in specs/049-answer-reliability/results.vi.md and regenerate offline fixtures.
## US1
- [x] T002 [US1] Reproduce a label without a name and an unchanged rejected answer in crates/notebook/tests/grounding/agentic.rs.
- [x] T003 [US1] Locate missing names in scoped excerpts in crates/notebook/src/agent/evidence.rs and reuse the recovery loop in crates/notebook/src/agent.rs.
## US2
- [x] T004 [US2] Exercise unseen and exhausted baseline evidence with the grounding fixtures in crates/notebook/tests/grounding/agentic.rs.
- [x] T005 [US2] Recover unseen evidence and check list coverage in crates/notebook/src/agent.rs.
## Verification
- [x] T007 [US2] Test and prioritize explicit external comparison systems after the case 17 miss in crates/notebook/src/agent/evidence.rs and crates/notebook/tests/grounding/agentic.rs.
- [x] T006 Run Rust quality checks and Playwright trials. Record outcomes and limitations in specs/050-evidence-completeness/results.vi.md.
