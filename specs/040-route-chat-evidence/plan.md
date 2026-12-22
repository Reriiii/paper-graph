# Implementation plan

Extend crates/notebook/src/agent.rs and agent/evidence.rs only on interactive turns. Reuse the existing caption normalizer, passage boundaries, 300-character excerpt IDs, prompt sizing, search and approval loop. Narrow caption requests can fail closed on a complete snapshot before ranking. Keep original quotes and require complete labelled row citations. Give short factual reads a smaller prompt and keep one full recovery. Review generated claims. Add one structured search verdict to first review only. No model switching, new API, schema migration or configuration.

## Constitution before and after design

I Rust only. II Existing scope, validated citation and transaction checks. III Source and feedback stay in JSON, literal search is bounded and read-only. IV Fixture regressions before fixes and workspace checks. V Existing dependencies only. All pass. No native exceptions.

## Validation

Add regression cases in crates/notebook/tests/grounding/agentic.rs. Run fixtures, targeted tests, leptos build and xtask check. Measure the frozen public sample separately from repeated controls through playwright-cli.
