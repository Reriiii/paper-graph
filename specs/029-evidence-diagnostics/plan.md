# Implementation Plan: Evidence diagnostics

## Summary

Reproduce the 028 audit on stored predictions. Add split-aware evaluation, a controlled single-read comparison, and delivery accounting. Keep production model routing unchanged pending a larger paired trial.

## Technical Context

Rust workspace, existing notebook examples and task-scoped diagnostics. Public JSON in ignored storage. No new crates, services, schema migration or native dependencies. NVIDIA handles live inference. Use offline synthetic unit and grounding tests plus a small public development smoke run.

## Constitution Check

Pre-design and post-design I–V pass. Rust only, validate published citations against observed source spans, keep annotations outside user requests, fail closed on invalid context, test offline and reuse existing search, reader, auditor and checkpoint infrastructure.

## Project Structure

- Examples share split validation and quote projection. The evaluator writes append-only attempts and successful checkpoints separately.
- Notebook diagnostics constrain the initial reader to retrieved, reference-backed or complete context. Reject partial sources and over-budget diagnostic windows explicitly. The normal agent retains tools.
- Agent search telemetry distinguishes candidates, delivery and repetition. No heuristic decides scientific correctness.

## Complexity Tracking

No exceptions. Claim review, packing and alternative routing require a measured baseline and independent comparisons before promotion.
