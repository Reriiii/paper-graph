# Release 7 targeted evidence recovery

## User story

When the answer to a compound question has validated citations for only some explicit parts, Paper Graph searches for the remaining parts before publishing it.

## Requirements

- Use existing question separators and follow-up context. Search terms originate in the user question and its conversation context.
- Keep recovery scoped to the selected ready sources. Allow one recovery pass and at most two answer generations.
- Preserve the supported first-pass claims and citation markers. Add only source-checked text from newly retrieved passages. Restore the first source previews when recovery yields no new support.
- Keep the existing broad refusal recovery and structured table and chart shortcuts.

## Acceptance

Offline fixtures must demonstrate recovery of a missing cited part, retention of the first answer on failed recovery, and scope isolation. Run the fixed Release 6 whole-document control and demonstrate a correct citation-backed addition on one real compound question with local inference.
