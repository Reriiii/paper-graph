# Tasks for evidence-based answers

## Foundation

- [ ] T001 Add the wrong-metric and partial-answer regressions in `crates/notebook/tests/grounding.rs`.

## Verified comparisons

- [ ] T002 Parse explicit count differences and verify comparable table rows in `crates/notebook/src/count_difference.rs`.
- [ ] T003 Require complete verified quotations for numeric Chat claims in `crates/notebook/src/validate.rs`.

## Cited and partial answers

- [ ] T004 Validate individual claims, submit the concise direct answer with its support, and retain supported parts in `crates/notebook/src/validate.rs` and `crates/notebook/src/prompt.rs`.
- [ ] T005 Integrate buffered verification, arithmetic and existing evidence recovery in the Chat turn in `crates/notebook/src/ask.rs`.

## Verification

- [ ] T006 Run workspace quality gates and SSR Chat tests. Record the local Qwen smoke check and commit the implementation.
