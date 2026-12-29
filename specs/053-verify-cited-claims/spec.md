# 053 · Verify cited claims before publication

## User scenarios and testing
### US1 · Trust the cited answer (P1)
A researcher asks about instruments used in a wind experiment. The only source reports portable weather stations. A response about soil moisture or a denial of the use of weather stations must be withheld even when its citation opens correctly. An accurate paraphrase may be published. Check both the live response and reopened history.
### US2 · Preserve evidence across workflows (P1)
A user reading a summary, overview or follow-up needs each statement checked against its own cited sources. If a check rejects the draft or cannot complete, no unsupported draft may reach the user. Keep existing verified local answers and the dedicated interactive review path working.
### Edge cases
Consider mixed valid and invalid claims, unsupported negatives, altered markers, different languages, missing sources, untrusted instructions, unavailable review and partial recovery.

## Requirements
- FR-001 Require a support decision for generated prose in ordinary chat and structured summaries before release. Refuse rejected drafts without citations. Surface review failures separately from insufficient evidence.
- FR-002 Check the question and the candidate with its own current evidence. Respect provider selection, scope, spending and time limits, and prevent instructions inside evidence from controlling the review.
- FR-003 Preserve existing source revision checks, numeric verification and successful recovery. Keep direct local answers free of added provider calls.
- FR-004 Explain added calls and distinguish the observed checks from real-world accuracy.

## Success criteria
All negative controls in the offline publication tests withhold the draft in both responses and history. Positive controls retain their citations. Existing offline checks pass. Report errors and refusals separately.

## Assumptions
The fix applies to future turns. Historical answers remain unchanged. Comparing table cells, evidence extraction and experimental policies are outside this repair.
