# 053 · Verify cited claims

## Setup
- [ ] T001 Inspect generated answer callers in crates/notebook/src/ask.rs and scripted providers in crates/web/tests.
## Foundation
- [ ] T002 Reproduce false acceptance and save a positive control in crates/web/tests/ask.rs.
## US1 · Support before publication
- [ ] T003 [US1] Reuse strict review in crates/notebook/src/agent.rs and gate generated text in crates/notebook/src/ask.rs per [turn state](data-model.md).
- [ ] T004 [US1] Check rejection, malformed decisions, scope and persistence through crates/web/tests/ask.rs.
## US2 · Cross-workflow coverage
- [ ] T005 [US2] Test reviewed analysis in crates/notebook/tests/analysis.rs and align recovery and browser scripts under crates/notebook/tests and crates/web/tests.
- [ ] T006 [US2] Document additional review calls in docs/configuration.md.
## Verification
- [ ] T007 Run cargo xtask check and report results and limits in specs/053-verify-cited-claims/results.vi.md.

## Dependencies and strategy
T001–T002 establish the failing case before US1. After T003 the API tests can run alongside US2 fixture updates. Documentation is independent of analysis tests. Finish with T007.
