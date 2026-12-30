# Evidence for the requested condition

Branch 055-evidence-scope · 2026-12-30 · Improve Chat after the 200-question diagnostic.

## User scenarios and acceptance

### US1 (P1) Trust a short answer
A reader asking about a change of domain or an experimental intervention needs a citation for that condition. Given two dataset names alone or a different intervention, withhold an affirmative answer even if a reviewer approves. Given an explicit matching condition, allow the normal independent review and show only its verified citations. Test English and Vietnamese.

### US2 (P2) Recover missed evidence
A reader asking about one paper needs a second look when the initial excerpts are insufficient. Given a clean first refusal and new specific matching text in the same paper, offer one final read. If none exists, decline immediately. A second refusal or failed review leaves no citations.

## Requirements
- FR1 Apply a shared check to affirmative binary claims in interactive Chat and ordinary draft review. Keep existing negative and source checks. Distinguish a domain shift from dataset identity and the requested intervention from another experiment.
- FR2 Keep evidence per claim. Uncited, unrelated or out-of-scope passages cannot authorize the result. Preserve translations where the requested relation is explicit.
- FR3 Reuse the turn's remaining read and deadline only for new, relevant material in a complete single-paper scope. Preserve existing targeted recovery, whole rows, prompt limits and reviewer veto.
- FR4 Record the cause of a recovery or rejection in local diagnostics without logging new source text. Keep provider choices, account restrictions and saved history unchanged.

## Success criteria and edge cases
Both observed failure patterns must be blocked with a permissive reviewer. Explicit controls must still publish. A missed fact must be recovered with its exact source and at most two reads. No new material, malformed abstention, unrelated evidence and a second refusal must end safely. Run offline regressions and report live diagnostics separately.

## Assumptions
A matching phrase is a necessary cue for selected high-risk relations. The reviewer still checks meaning. The development slice is unsuitable for certifying accuracy. No change to extraction, billing, model routing or evaluation labels.
