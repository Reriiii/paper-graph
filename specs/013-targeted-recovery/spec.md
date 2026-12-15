# Release 7 targeted evidence recovery

## User story

When the answer to a compound question has validated citations for only some explicit parts, Paper Graph searches for the remaining parts before publishing it.

## Requirements

- Use existing question separators and follow-up context. Search terms originate in the user question and its conversation context.
- Keep recovery scoped to the selected ready sources. Allow one recovery pass and at most two answer generations.
- Keep the first validated partial answer if recovery fails or loses previously supported parts. Publish source IDs matching the selected answer.
- Keep the existing broad refusal recovery and structured table and chart shortcuts.

## Acceptance

Offline fixtures must demonstrate recovery of a missing cited part, retention of the first answer on failed recovery, and scope isolation. Run the fixed Release 6 whole-document control and one real compound diagnostic with local inference.
