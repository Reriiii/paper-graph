# Feature Specification: Product readiness

**Branch** 045-product-readiness · 2026-12-23

## User Scenarios & Testing

### User Story 1 - Start a local workspace (Priority: P1)

A Windows reader can unpack a release folder, start the app without a compiler, create a topic and find text without an API key. On a new workspace, show the shortest path from a PDF to a cited answer and where to configure the provider. Test from outside the checkout.

### User Story 2 - Recover a failed question (Priority: P1)

A researcher sees which step failed and how to proceed, can edit or retry a failed draft, and can see the saved failure after reopening a conversation. An unfinished reply must be checked before retrying. Test with a simulated output limit and a failed connection.

### User Story 3 - Verify a result (Priority: P2)

A reader can inspect timing and models, open cited text and return to the question. Verify the packaged app from upload to a highlighted answer, using a public or generated PDF.

### Edge Cases

Missing assets, pre-existing package directory, missing key, changed draft, incomplete saved turn, busy chat, unanswerable query and narrow screens.

## Requirements

### Functional Requirements

- FR-001 Build a portable Windows folder containing only the application, required runtime, public assets and instructions. Refuse incomplete builds and protect existing folders.
- FR-002 Keep the default loopback binding and existing data rules. Explain local search, model setup and what hosted processing sends.
- FR-003 Identify the failed stage when known, distinguish output exhaustion and connectivity, and offer a relevant next action without exposing secrets.
- FR-004 Retry only on explicit request. Respect current source selection, model settings, edits and duplicate-send guards. Keep saved history.
- FR-005 Make evidence and activity reachable from a saved reply. Keep citation validation and refusal semantics.

### Key Entities

Release folder, workspace, conversation, draft, activity step and citation.

## Success Criteria

### Measurable Outcomes

An isolated launch serves all three browser assets without build tools or an API key. A deliberate retry sends one question and no automatic retries occur. A saved answer opens a matching citation. All three stories have offline tests and an interactive check.

## Assumptions

Windows x64 is the first distribution target. The user provides credentials and optional OCR models separately. Publishing a release, signing and switching default providers are out of scope.
