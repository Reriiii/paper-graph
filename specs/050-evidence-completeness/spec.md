# 050 · Evidence completeness

## User scenarios and testing
### US1 · Verify named facts (P1)
When a reply names entities but cites only their anonymous labels, ask for the missing support within the existing turn. A revised answer must cite the link or omit the unsupported detail. Verify that an unrelated paper cannot supply the missing names and an unchanged unsupported reply is declined.
### US2 · Recover missing list evidence (P2)
When asking for baselines, datasets or comparison methods in a paper, I want the reader to check relevant passages outside its first view before declaring there is no answer. If no new evidence exists, stop. Preserve grouped rows, direct answers and the scope of the original request.
### Edge cases
Several papers, incomplete indexes, a repeated rejected draft, a section containing earlier work and unavailable evidence must not lead to extra unbounded searches or weaker validation.

## Requirements
- FR-001 Retain 049 source selection, citation identity checks and refusal behavior. Never add a citation on a lexical match alone.
- FR-002 For single-paper answers, identify specific names in the document that appear in the answer but are absent from the claimed excerpts. Show missing evidence to the reader as untrusted data for correction. A second failure must not be published.
- FR-003 For a single paper, seek unseen evidence for baseline and dataset questions locally. Check alternative groups and conditions when reviewing lists.
- FR-004 Preserve the existing one recovery, prompt, citation and time limits. Do not introduce an extra external retrieval, indexing, provider, credential or storage requirement.
- FR-005 Compare targeted live cases with 049 and keep refusals, timeouts and errors in the report.

## Success criteria
All deterministic scenarios pass offline. A missing name can be repaired with verifiable citations, a repeated error is withheld, and a supported direct answer requires no extra reader call. Report changes in support, completeness and latency separately.

## Assumptions
Interactive NVIDIA chat, English and Vietnamese questions. The check is conservative and does not attempt full named entity recognition. No public benchmark claim from targeted QASPER cases.
