# Verify each question part in Chat

## User scenarios and testing
- US1 P1. When I ask two or three explicit questions about one selected paper, I need a supported answer to each. Test that a partial draft is corrected or withheld, including a bare yes or no.
- US2 P1. A reviewer should identify a different cited claim answering each part. Test a mistaken approval with incomplete or invalid assignments and a fully supported reply. Allow reuse of a passage across claims.
- Edge cases include reordered claims, repeated content, single questions with conjunctions and insufficient evidence.

## Requirements
- FR1 Reuse the existing bounded question split. Keep the original question and parts as data.
- FR2 Require per-claim support and valid coverage before publication. Retain all existing citation, scope, and reviewer checks. Abstain without citations on unresolved gaps.
- FR3 No extra provider stage, new setting or persistent data. Keep ordinary single questions compatible.

## Success criteria
Offline tests reproduce the previous defect and verify correction, refusal, and ordinary single-question behavior. Keep the two-read limit. Measure actual responses separately from deterministic tests.

## Assumptions
Only complete, explicitly selected single-paper Chat turns. Implicit lists are still handled by 057. Part assignment is a reviewer judgment.
