# 053 · Verify cited claims

## Summary
Require a structured support decision after citation resolution and before any ordinary generated draft can be accepted. Keep the agent's separate review and direct evidence routes.

## Technical context
Rust 2024 workspace. Reuse AskService, AnswerSources, the existing support response, provider traits and metered calls. No new dependencies. Work within the current turn deadline and budget. Review the cleaned candidate and only its own cited evidence as untrusted data. Include the active question, never a previous answer as proof. A negative decision produces an empty refusal. Review transport or decoding failures cannot release the candidate.

## Constitution check
Before design and after design, I and V pass with existing Rust modules. II requires both support and current citations. III keeps user data out of instructions and restricts evidence to the authorized prompt. IV requires failing offline regression tests, positive controls and the full quality gate.

## Project structure
- crates/notebook/src/ask.rs and ask/review.rs handle draft acceptance and typed support decisions. Reuse the existing agent negative-evidence check. Keep the agent's separate decision schema unchanged.
- crates/notebook/tests and crates/web/tests cover scope, recovery, model selection, stream and persistence.
- docs/configuration.md records provider calls. See research.md, data-model.md, contracts/review.md and quickstart.md.

## Complexity tracking
No exceptions. Additional inference can increase latency and cost. A second judgement can still make the same mistake.
