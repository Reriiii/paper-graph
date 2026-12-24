# Evidence accuracy in research chat

Branch 047-evidence-accuracy • 2026-12-24

## User scenarios and tests

### US1 — Dataset provenance (P1)

A reader asks which dataset the selected study used. A related study used the same data. Prefer the authors' own statement and ensure that a prior-work citation by itself cannot be presented as proof of the current study's choice.

### US2 — Adjacent tables (P1)

A researcher asks for the maximum improvement when increasing a count across datasets. Read the two neighbouring panels independently. Require complete aligned values and a unique pair of comparable columns. Cite the supporting data, including the winning row. Decline incomplete or ambiguous comparisons.

### US3 — Labelled chart differences (P1)

A reader asks for the largest decrease between two series across all positions. Identify the figure using its caption and question context, verify the printed values on the original page, then compute the result. Allow page uploads only through the user's configured visual verification path. Make the evidence page and verification step inspectable.

### Edge cases

Multiple candidate figures, missing positions, swapped series, partial tables, prior work and stale or unselected papers must not produce unsupported answers.

## Requirements

- FR-001 Bring direct provenance into the reader and reviewer evidence. Require a supported link between the dataset and the target work before publishing an extractive dataset name.
- FR-002 Separate supported adjacent panels using their own headers and row labels. Retain original text when reconstruction is uncertain.
- FR-003 Compare complete aligned observations with explicit units and labels. Never use a caption as proof of unobserved numbers.
- FR-004 Respect source selection, input limits, configured vision consent, metering and persistent citation validation.
- FR-005 Preserve the current review budget and avoid new provider calls for locally verified table arithmetic.

## Success criteria

In offline fixtures the direct dataset statement wins over a prior-work distractor, every recovered row has its correct header and values, each supported maximum is correct and cited, and malformed or ambiguous cases yield no invented evidence. Validate using public PDF cases separately from the offline suite.

## Assumptions

Scope is single-paper research chat. The change targets regular paired numeric tables and labelled series. It leaves general-purpose chart digitization, new models and a leaderboard run out of scope.
