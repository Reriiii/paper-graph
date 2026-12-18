# Verified evidence for direct questions

## User scenarios and testing

### US1 (P1) Find the supporting passage
As a reader I want the passage connecting my subject and requested fact to precede
scattered keyword mentions. Test competing passages, tie order and irrelevant questions.

### US2 (P1) Check the inference
As a reader I want the answer checked against the relation I asked for. A name on
an unrelated list does not establish a leadership role. A statistic for an inclusive
threshold does not establish the corresponding strict threshold. Test both directions
and conflicting sources.

### US3 (P1) Keep verified answers
As a reader I want independently supported values to survive an unnecessary missing
field or a misplaced source marker. Test unknown IDs, ambiguity, contradictions,
unsupported qualifiers and explicit refusals.

## Requirements
Use only the current authorized passages. Maintain existing budgets, exclusions,
citation numbering and the distinction between full and incomplete answers.
Do not persist intermediate reasoning or rejected text in chat. Never use reference
labels in ranking, validation or recovery.

## Success criteria
Offline fixtures demonstrate a ranking win, prevent a false claim and recover
a supported answer. Compare ranked evidence, refusals and citation overlap on
the same public sample before and after. Report losses and limitations.
Run the full Rust quality gate and frozen validation replay.

## Assumptions
English text lookups are the first target. Visual checks, graph comparisons and
multi-part evidence recovery keep their existing paths.
