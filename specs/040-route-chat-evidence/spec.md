# 040 Route chat by evidence and review risk

Branch `040-route-chat-evidence` from 039 · 2026-12-22

## User stories and acceptance

1. P1. As a reader asking about a table or figure I need the row or caption in context. A split labelled row stays together in interactive prompts and a cited row includes all its parts. Every marker resolves within one authorized source. An explicitly requested caption missing from a complete paper must not produce a speculative answer.
2. P1. As a user asking a direct factual question I want a focused first read. Complex, multi-paper and partial scopes keep the full reasoning context. Refusals with no claim finish without a paid audit. Every generated claim still requires approval.
3. P2. As a reader I want one targeted repair when the first draft lacks support. A reviewer can request a short literal search in the authorized snapshot. An invalid or fruitless lookup cannot publish. Final review cannot restart the loop.
4. P2. As a maintainer I need fresh questions separated from development controls. Record timeouts, provider errors, refusals, citation validity and correctness separately.

## Requirements and success

Use existing permissions, budgets, deadline and persistence checks. Keep explicit evaluation policy and ordinary non-agent chat stable. No new providers or indexing. A focused read has at most 12 quotes, a full one at most 32. Never expose reference answers to the model. No more than two interactive reads and two reviews. A missing caption check must be narrow enough to leave ordinary mentions to the Reader. Test direct facts, duplicate or missing captions, split rows, search and refusal offline. Report all three preselected public cases even on failure.
