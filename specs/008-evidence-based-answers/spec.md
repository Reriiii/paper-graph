# Feature Specification: Evidence-based answers

**Feature Branch**: `008-evidence-based-answers`

**Created**: 2026-12-15

**Status**: Ready for implementation

## User Scenarios & Testing

### User Story 1 - Verify a numerical comparison (P1)

A researcher asks how many more QA pairs one dataset has than another. Chat presents the computed difference and cites the two labelled rows. If the only evidence is flattened text with unclear headers, Chat identifies the gap.

1. Given two unambiguous rows from the same table, a supported count comparison uses the requested metric and reproduces the exact difference.
2. Given unrelated column values, conflicting rows, different measurement conditions, or incomplete source text, the answer withholds the unsupported difference.

### User Story 2 - See a direct answer and inspect each claim (P1)

A reader asks a question about selected papers. Chat starts with the concise supported answer and attaches a clickable citation to each factual statement. The displayed and saved answer uses the same verified content.

1. Given a yes/no question and cited support, a standalone cited answer precedes its explanation.
2. Given a draft containing supported and uncited sentences, only the cited sentences are published.
3. Given a numerical statement, only a complete quote verified against current evidence or a calculation from verified rows can be published.

### User Story 3 - Get the supported part of a compound answer (P2)

A reader gets the facts the selected sources support and a clear message about missing evidence. If no claims can be supported, Chat uses the existing bounded evidence recovery and can return its standard refusal.

## Requirements

- **FR-001**: Preserve the current topic, selected paper scope, model providers, source links and saved conversations.
- **FR-002**: Check final factual statements and current citation markers before streaming or writing the answer.
- **FR-003**: Ground numerical statements in exact complete source excerpts. Compute explicit count differences from comparable labelled rows, with the operands and precise citation excerpts available for inspection.
- **FR-004**: Keep supported parts and indicate evidence gaps. With no supported claims, recover evidence within the existing limit or refuse.
- **FR-005**: Keep default tests offline and test both the successful and ambiguous versions of the table comparison.

## Success Criteria

- **SC-001**: The synthetic SnapNTell regression gives 71,980 from 75,680 and 3,700 under QA pairs. The same fixture rejects a comparison of unrelated entity counts.
- **SC-002**: Unknown markers and unsupported numeric sentences never appear in the published answer.
- **SC-003**: A test turn preserves a valid cited answer alongside an explicit gap, and saved citations open the original evidence.

## Assumptions

A verified difference starts with an explicit count question and labelled rows in a single comparable table. Arbitrary formulas and reconstruction of ambiguous table grids remain document-understanding work. Citation placement checks do not serve as a general semantic entailment judge.
