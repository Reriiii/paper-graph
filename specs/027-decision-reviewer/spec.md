# Feature specification • Decision reviewer
Branch 027-decision-reviewer, 2026-12-19. Research experiment B.

## User scenarios and testing
### US1 (P1) Independent review
An evaluator can ask for an independent assessment of a cited draft while keeping
the same reader, tools and sources. Given a complete, supported proposal the
review can approve it. Given a contradiction, uncertainty or missing evidence,
the reader investigates or gets deeper review. Invalid citations cannot pass.
### US2 (P2) Comparable results
An evaluator can reproduce the 19 archived questions and compare quality,
refusals and reader calls with the previous run. Existing results stay intact.

## Requirements
- FR1. Select the reviewer explicitly. Keep app defaults and other experiments unchanged.
- FR2. Record responsiveness, completeness, support and contradiction separately.
  Only cited material may establish support. Check the full visible context for conflicts.
- FR3. Keep refusals, partial answers and corrections under deep review. Provider
  failure must be visible and cannot by itself approve or refuse an answer.
- FR4. Keep generated data separate from instructions. Never expose credentials.
- FR5. Use separate resumable results, preserving question IDs, citations,
  reviewer outcomes and call counts. The paused 200-question run stays paused.

## Edge cases and entities
An assessment belongs to one candidate, its question, excerpts and cited IDs.
Missing, malformed or out-of-range scores require a recorded fallback.
A turn timeout remains a technical failure.

## Success criteria
The fixture suite covers acceptance, uncertainty, rejection and missing evidence.
Zero unsupported fixture proposals are published. Compare both F1 scores on
identical questions and count calls with retries separately. Keep the experiment
opt-in until quality holds up on unseen papers with fewer Super calls.

## Assumptions
Only public text from the existing QASPER benchmark may be sent in this experiment.
The small sample measures feasibility and regressions.
