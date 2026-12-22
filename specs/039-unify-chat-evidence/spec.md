# Shared evidence for interactive chat

039-unify-chat-evidence · 2026-12-22 · Based on 038

## User scenarios and acceptance

1. P1. As a reader comparing a table in a selected paper, I want the header and all labelled values together. A long complete row can be cited in full. A tied, duplicate, incomplete or ambiguous row cannot produce a certified winner.
2. P1. As a reader using hosted chat I want the same verified document tools as standard chat. A supported question about a chart, a boxed URL, a count or a page can be answered with its exact source without text generation. A missing or replaced source must not authorize a claim.
3. P2. As a reader I want to avoid unnecessary remote work. For a recognized comparison in one complete paper, verify locally before remote search. Ordinary questions still use the configured search, including graph assistance when enabled. Users can distinguish local checks and generated work.

## Requirements

- FR1 Preserve bounded labelled rows across selection, calculation and citation. Keep prose bounded. Unsupported structures remain unverified.
- FR2 Share existing scoped tools, including configured visual verification. Keep cancellation, deadlines, source snapshot checks, provider boundaries and existing explicit evaluation paths.
- FR3 Preserve the current interactive read and review limits. Do not spend the last read requesting evidence that cannot be consumed.
- FR4 Record per-role latency and available token counts in opt-in diagnostics. Omit document content, prompts, answers and secrets.
- SC1 Offline tests exercise both routes, positive and negative controls, stale sources and a long row. All workspace gates pass.
- SC2 Recheck public pilot comparisons with Playwright. Report provider use, result, citations and elapsed time separately. No claim for unseen questions.

## Scope

No model change, new provider, new network destination, database migration or broad PDF reconstruction. Benchmark labels stay out of model inputs.
