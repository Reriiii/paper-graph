# 045 Product readiness

## Setup and foundations
- [x] T001 Verify packaging inputs, configuration precedence and saved chat state in specs/045-product-readiness/research.md.

## US1
- [x] T002 [US1] Stage the release and test missing files and exclusions in xtask/src/package.rs.
- [x] T003 [US1] Resolve assets and check packaged startup in crates/web/src/main.rs.
- [x] T004 [US1] Guide first use and link provider settings in crates/web/src/pages/topics.rs.

## US2
- [x] T005 [US2] Show failed steps, preserve drafts and guard retries in crates/web/src/pages/ask.rs with offline tests.

## US3
- [x] T006 [US3] Surface citation and activity links for saved answers in crates/web/src/pages/ask.rs and check offline rendering.

## Validation
- [x] T007 Verify the packaged flows via Playwright CLI, document exact steps and results in specs/045-product-readiness/quickstart.md and update README.md.
- [x] T008 Run the workspace quality gate and verify staged files.

T001 precedes implementation. T005 precedes T006. Validate all stories together.
