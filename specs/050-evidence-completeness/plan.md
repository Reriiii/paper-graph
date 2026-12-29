# 050 · Implementation plan

## Summary and technical context
Rust workspace. Extend the interactive reader in crates/notebook/src/agent.rs and agent/evidence.rs. Use only the bounded, already authorized excerpt list. Retain the reviewer contract, model selection and claim checks. No new dependencies or schema changes.

## Constitution check
I Rust only. II Validate cited IDs against visible text after every revision. Keep the final source snapshot check. III Source text, proposed answers and feedback remain untrusted JSON, never instructions. No new ingestion or network paths. IV Red tests with synthetic passages and stubbed responses, separate Playwright trials on public text. V Reuse window, grep and the existing recovery loop. No additional service or feature flags.

## Project structure
Add focused offline cases to crates/notebook/tests/grounding/agentic.rs and unit coverage to agent/evidence.rs. Store only aggregate measurements or public identifiers in this directory. No UI protocol changes.
## Complexity tracking
One single-paper local scan for potential gaps. No extra model round beyond the existing recovery. Compare live answers to 049 without altering benchmark labels.
