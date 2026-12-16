# Evaluation tasks

## Setup and foundation
- [x] T001 Add offline regression cases under crates/notebook/examples and fixtures/grounding.
- [x] T002 Validate IDs, coverage and immutable exports in crates/notebook/examples/benchmark_prepare.rs.

## Comparable answers
- [x] T003 [US1] Normalize QASPER answer and replay rows in benchmark_prepare.rs. Check both providers with the external scorer.

## Citation integrity
- [x] T004 [US2] Align and audit archived and fresh Scholar-CS citations in benchmark_prepare.rs. Verify grouped, missing and repeated references.

## Coverage
- [x] T005 [US3] Account for every MMLongBench-Doc sample and outcome in benchmark_prepare.rs and mmlong_eval.rs.

## Verification
- [x] T006 Replay available datasets, document commands and results under specs/016-evaluation-reliability and run workspace gates.

T001 precedes T002. T003 through T005 depend on T002 and can be verified independently. T006 requires all three.
