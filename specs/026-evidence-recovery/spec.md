# Feature Specification — Recover missing evidence
Branch `026-evidence-recovery` • 2026-12-19 • Requested for scientific notebook QA

## User Scenarios & Testing
### User Story 1 — Investigate a gap (P1)
A reader asking for baselines should get the cited comparisons even when the initial wording misses them.
Given a weak first search and a reviewer identifying missing comparisons, when alternate terminology finds
the comparison section, then answer from that section. If all useful leads fail, explain the limitation.
### User Story 2 — Preserve useful results (P1)
Given one verified part and one unavailable measurement, show only the supported part with citations and
a visible partial label. Preserve the distinction after reloading. Show a processing error on failed processing.
### User Story 3 — Inspect visual evidence (P2)
Given a selected paper with a readable table, when a cell is requested, inspect the relevant source on
demand. Cite the underlying source. A missing image or a caption alone cannot supply values.
### User Story 4 — Audit quality (P2)
An evaluator can inspect reasons, searches, elapsed time and partial results separately from complete
answers. Existing paused runs must remain unchanged.

## Requirements
- FR1. Search within authorized sources only. Rephrase, search by section, inspect references, reopen
evidence and discard unhelpful working context without losing the history of attempts.
- FR2. Require actionable feedback or an explanation of exhaustion. Stop repetition, respect cancellation,
time and spending limits, and never treat malformed output as evidence of absence.
- FR3. Separate complete, partial, insufficient and technical outcomes. Verify claims before publication.
- FR4. Make originally available figure and table evidence accessible without silently expanding cloud access.
- FR5. Maintain comparable evaluation outputs and capture the reasons for missed answers.
### Edge cases
Unavailable sources, conflicting evidence, repeated requests, bad citation IDs, deleted sources and
instructions embedded in text or pixels must never yield unsupported answers.
### Key entities
Question, scoped source, excerpt, evidence gap, review verdict and outcome.

## Success Criteria
Each recovery fixture must cite its expected original source. Zero unsupported fixture claims may be
published. All terminal paths have a distinguishable outcome. A verified first answer needs no extra
investigation. Report accuracy and latency only for comparable completed samples.
## Assumptions
The paused 200-question run stays paused. The app uses the existing NVIDIA provider boundary.
