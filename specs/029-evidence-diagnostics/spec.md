# Feature Specification: Evidence diagnostics

**Branch** `029-evidence-diagnostics` · 2026-12-20

## User Scenarios & Testing

### User Story 1 - Trust citation scores (Priority: P1)

An evaluator can replay saved answers with exactly the paragraphs touched by their published quotes. Given two paragraphs in one passage, citing only the second must leave the first out. Previously reported scores remain reproducible.

### User Story 2 - Separate reading from retrieval (Priority: P1)

A maintainer can compare the same reader on development questions using retrieved text, annotated source paragraphs and full text when it fits. No reference answer enters a prompt. Ineligible inputs have explicit reasons and paired scores cover identical questions.

### User Story 3 - Inspect failed investigations (Priority: P2)

A maintainer can distinguish missing context, repeated evidence and technical failures. When a tool finds twenty new excerpts and shows sixteen, only delivered excerpts count toward progress.

### Edge Cases

Repeated text, Unicode, boundary whitespace, overlapping excerpts, multiple annotations, refusal, missing images, truncated runs, invalid citations and mixed checkpoints.

## Requirements

### Functional Requirements

- FR-01 Keep training, development and locked test runs separate. Disallow annotated context on test.
- FR-02 Resolve citations to source locations. Reject unverifiable replay and retain legacy scoring.
- FR-03 Compare contexts under identical reader and review settings. Expose exclusions and preserve source identity.
- FR-04 Keep attempt history including failures without credentials or prompt text. Show actual tool delivery.
- FR-05 Keep experimental context and model policies isolated from user workspaces.

### Key Entities

A run identifies its corpus, build and arm. A citation refers to an excerpt. An attempt records execution separately from the final prediction.

## Success Criteria

### Measurable Outcomes

- Reconcile all 53 archived rows or report every unresolved row without imputing evidence.
- Reject mixed splits and unknown citations in offline fixtures. No annotated answer or rationale reaches the reader.
- Account for every selected development question in each pilot arm, including technical failures and exclusions.

## Assumptions

Development uses public QASPER v0.3. The first paper in sorted development order is the smoke cohort. Historical test IDs are regression data only. Deployment requires separate product validation.
