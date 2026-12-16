# Reliable offline benchmark evaluation

**Branch** `016-evaluation-reliability` · 16 December 2026

## User scenarios and testing

### US1 · Comparable answers (P1)
A reviewer can prepare saved QASPER predictions and provider replies with one policy. Presentation variants of the same answer must have the same scoring text. Original explanations and paragraph evidence remain available.

### US2 · Citation alignment (P1)
A reviewer can trace each Scholar-CS marker to its source and its position within a claim. Trailing references stay with the previous sentence. Unresolved links are visible and prior support judgments are discarded.

### US3 · Complete coverage (P1)
A reviewer can distinguish answers, refusals, failures and absent rows across a fixed MMLongBench-Doc cohort. A failed document must never earn credit for abstaining.

## Requirements

- FR1. Keep input files immutable, refuse to overwrite results, validate identifiers and reject malformed rows and duplicate predictions before publishing results.
- FR2. Use answer text and explicit status for normalization. Never choose transformations based on reference answers. Preserve numerical lists and noncitation text.
- FR3. Handle stored Scholar-CS comparisons and fresh application rows. Preserve source order, bind explicit identifiers, report invalid links, and avoid carrying sources across sentences or paragraphs.
- FR4. Count every selected question with missing predictions included. Separate deterministic diagnostic scores from externally judged results.
- FR5. Use synthetic offline regressions and replay available benchmark outputs without inference.

## Success criteria

- Both 20-question replays score with zero missing predictions. An invalid or repeated ID fails validation.
- The two-claim fixture associates each citation with its own claim. Broken references are reported without silently renumbering them.
- The text run accounts for all 1,082 questions exactly once. Failure and abstention counts can be independently reproduced.

## Assumptions and edge cases

Public benchmark snapshots are local. No changes to web answers, retrieval, provider settings or external graders. Empty replies, unknown statuses, Unicode punctuation, Markdown links, grouped citations and mismatched cohorts require explicit handling.
