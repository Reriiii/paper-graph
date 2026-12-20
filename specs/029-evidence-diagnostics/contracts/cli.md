# Evaluation interface

The evaluator accepts `--split dev|train|test` before the mode. The scorer accepts the same option after the paper count. Historical scoring defaults to test. Use `--spans` for strict quote projection on cached traces. Diagnostic reader modes operate on development or training only. Never use diagnostic predictions for release evaluation.
