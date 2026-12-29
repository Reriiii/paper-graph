# 051 · Limited QASPER diagnostics
## User scenarios and testing
### US1 · Budgeted run (P1)
A developer can select a small deterministic sample from the public development split, cap wait time, and exercise the current chat policy without touching the user's notebook. Invalid inputs fail before generation.
### US2 · Watch and audit (P1)
A terminal shows a progress bar, current stage, elapsed time, completion counts, answer F1 and evidence F1. The developer can inspect individual results and timeouts even after interruption.
### Edge cases
Reject out of range samples and missing credentials. Retain timeouts and distinguish valid refusals from errors.
## Requirements
- FR-001 Bound live questions and per-turn time. Do not pass labels as context or change chat defaults.
- FR-002 Report scored denominators, latency and failures. Persist local per-question evidence and timing with no keys.
- FR-003 Use existing scoring semantics. Keep provider-dependent diagnostics outside CI.
## Success criteria
Verify a limited sample, a timeout and an offline scoring control. Logs survive partial runs. Provide a copyable PowerShell command.
## Assumptions
QASPER dev v0.3 text, public documents, single-paper chat, fixed Super / BGE-M3 / Cohere.
