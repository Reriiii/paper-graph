# Evidence routing for NVIDIA research QA
Branch 028-evidence-routing • 2026-12-19

## User scenarios and testing
### US1 (P1) Locate lost evidence
An evaluator can replay the ranked and visible excerpts associated with a draft and
compare their paragraph coverage without sending any data to a provider.
### US2 (P1) Verify the requested subject
A reader asking which component is used should receive the component, even if a
competing system appears beside it. A fresh evidence check cannot see a draft or verdict.
### US3 (P2) Investigate missing facts
When the answer is incomplete, an evaluator can compare lookup arguments from a smaller
model with optional action selection. A router outage cannot approve or refuse a claim.
### US4 (P2) Recover visual evidence
In an explicitly selected public image test, page extraction may guide an independent
pixel check. A missing page never supplies a measurement.

## Requirements
- FR1. Keep a separate control, isolate checkpoints and preserve existing scoring and defaults.
- FR2. Record scope, ranked candidates, selected spans, drafts, reviews and call roles
  only for local public evaluations. Exclude reference answers from inference.
- FR3. Require validated visible citations. Handle uncertainty with investigation or
  deep review. Reject invalid witness IDs and ignore embedded commands.
- FR4. Confine lookup proposals to approved actions and the selected papers.
  Shadow advice cannot change a tool or publish an answer.
- FR5. Use explicit authorization for each image mode, bounded inputs, fallback
  on optional provider failure, existing cancellation and metering boundaries.
- FR6. Compare the established 19-question diagnostic and separate unseen papers
  without restarting the paused job. Keep experimental modes opt-in.

## Edge cases and entities
An excerpt maps to a paper, passage, character interval and optional page.
Ambiguous roles, missing formula values, repeated lookups, malformed answers and
technical failures need distinct traces.

## Success criteria
Offline checks cover all four scenarios, coverage is measurable per stage,
no unverified image content is published, and legacy paths make no new calls.
Report paired scores and per-role work separately from readiness for release.

## Assumptions
The [design](../../docs/nvidia-qa-design.md) is the research target. Promotion
requires separate validation on unseen paper groups.
