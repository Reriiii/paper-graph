# Feature Specification: Answer reliability

**Branch** `044-answer-reliability` · 2026-12-23 · User request 044

## User Scenarios & Testing

### User Story 1 - Rank explicit values (Priority: P1)

A reader asks which named entry has the highest or lowest stated metric in a numbered table or which panel has the highest or lowest mean. Given comparable evidence, identify the unique winner with its peers. Decline ties, conflicting units, repeated identities and incomplete panel sets. Test both English and Vietnamese independently of a provider.

### User Story 2 - Verify selected sources (Priority: P1)

A researcher requests the result for each of two selected papers. Return separate results with per-paper citations even when caption numbers coincide. Reject missing evidence in either paper. A reviewed cross-paper comparison must cover the requested papers before publication.

### User Story 3 - Measure generalization (Priority: P2)

A maintainer can reproduce the offline checks and inspect an independent small public sample. Preserve errors and refusals in the denominator.

### Edge Cases

Repeated captions, truncated rows, duplicate or near-tied chart panels, unsupported wording, unselected sources, incomplete snapshots, excessive proof and unavailable providers.

## Requirements

### Functional Requirements

- FR-001 Compare exactly named columns in a single indexed table with explicit direction. Preserve the original row labels and units.
- FR-002 Verify a complete, distinct set of calibrated panels and decline malformed or ambiguous sets.
- FR-003 Scope comparable evidence by paper and caption. Require both sides for explicit two-paper requests and preserve links to every peer within ten citations.
- FR-004 Keep unsupported open-ended questions on their existing path. Never add provider calls for a verified local result.
- FR-005 Freeze public evaluation IDs before implementation. Report evidence quality, refusals and failures separately.
- FR-006 A ruled table with plausible captions on both sides must not publish synthetic rows under an ambiguous caption. Preserve the original page text.
- FR-007 Keep local context when a single binary citation or a numeric comparison is split into excerpts. Review and publish the same evidence within the ten-citation limit.

### Key Entities

Source revision, paper, caption, row, chart panel, cited excerpt and answer.

## Success Criteria

### Measurable Outcomes

All positive fixtures identify the expected source and winner. Negative fixtures publish zero unsupported citations. Each paired answer covers both papers without borrowing values. All four frozen cases receive an outcome, including timeouts and errors.

## Assumptions

Local ranks describe indexed rows. Missing rows in the original PDF cannot be inferred. Only explicit requests for per-paper results aggregate local ranks. No head-to-head or leaderboard claim.
