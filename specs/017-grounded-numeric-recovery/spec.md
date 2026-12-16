# Grounded recovery for short numerical answers

16 December 2026 · 017-grounded-numeric-recovery

## User scenarios and tests

### US1 · Current citations (P1)
A reader receives the same cited chat answer when a provider uses spaces, a full-width bracket or a marker immediately after a word. Unknown IDs cannot create evidence. Refusals remain refusals.

### US2 · Verifiable quantitative evidence (P1)
When a concise model reply fails normal numerical validation, show a complete, uniquely matched quotation from the cited passage for a supported simple question. Never publish a rewritten number as a verified fact. Retain refusal on conflicting, incomplete or unsupported evidence.

### US3 · Regression measurement (P1)
A reviewer can compare the previous and revised validation paths on the same captured answers and prompts offline. Preserve access to raw material locally. Distinguish refusal rates from accuracy.

## Requirements

- Apply formatting fixes only to buffered chat output. Preserve ordinary brackets, source IDs and link destinations.
- Restrict additional numerical evidence recovery to single-part direct answers with one valid source. Require an exact quantity, local context and an unambiguous complete sentence. Reject partial digits, wrong units, unsafe quoted content, comparison calculations and altered quotations.
- Never expand retrieval scope, rerun generation or use gold answers for selection. Maintain live citations, matching quote preview, output limits and refusal safeguards.
- Test examples and counterexamples offline. Keep user content and model traces out of version control.

## Success criteria

Demonstrate recovery on a real frozen prompt, reject swapped-value and ambiguity fixtures, preserve all previously valid regression cases and record paired outcome counts. Keep inference calls at zero for validation.

## Assumptions

Use saved prompt and completion pairs for measurement. Existing MMLongBench-Doc text outputs lack unvalidated model replies. Changes to visual page location and OCR are independent of this test.
