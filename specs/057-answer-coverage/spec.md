# Answer coverage in scoped Chat

057-answer-coverage · 2026-12-30

## User scenarios and testing
- US1 P1. When I ask which variants or categories a paper examines, I need the detailed account even when an earlier summary gives only examples. Test with a long source and a relevant list beyond the first prompt.
- US2 P1. When I ask for a list, an illustrative subset must not be presented as exhaustive. Give the reader a chance to fix a partial reply. A corrected reply still requires evidence and review. An explicit request for examples may return a subset.
- Edge cases include split text, mixed languages, similar terms in other papers, examples with no complete list and instructions embedded in excerpts.

## Requirements
- FR1 For English and Vietnamese list requests in a complete single paper, bring related enumerations into the evidence window using only authorized text. Preserve citation locations, group integrity and existing caps.
- FR2 Distinguish examples and complete lists. Block a known incomplete answer even on the last read. Keep other answer types, provider policies and refusal checks intact.
- FR3 Use the existing recovery allowance. Report retrieval, completeness, abstentions and latency separately. Never use reference labels for retrieval or generation.

## Success criteria
Synthetic regressions must verify visibility, repair, refusal with zero citations, and accepted counterexamples. Keep the two-read limit and pass the workspace gate. Check public cases separately from offline tests.

## Assumptions
Work with extracted text, no new services or weights. No claim of exhaustive semantic verification.
