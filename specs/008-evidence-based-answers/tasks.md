# Tasks for evidence-based answers

## Foundation

- [x] T001 Add the wrong-metric and partial-answer regressions in `crates/notebook/tests/grounding.rs`.

## Verified comparisons

- [x] T002 Parse explicit count differences and verify comparable table rows in `crates/notebook/src/count_difference.rs`.
- [x] T003 Require complete verified quotations for numeric Chat claims in `crates/notebook/src/validate.rs`.

## Cited and partial answers

- [x] T004 Validate individual claims, submit the concise direct answer with its support, and retain supported parts in `crates/notebook/src/validate.rs` and the Chat prompt.
- [x] T005 Integrate buffered verification, arithmetic and existing evidence recovery in the Chat turn in `crates/notebook/src/ask.rs`.

## Verification

- [x] T006 Run workspace quality gates and SSR Chat tests. Record the local Qwen smoke check and commit the implementation.
