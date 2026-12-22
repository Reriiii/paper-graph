# 043 · Verifiable table comparisons

## Scenarios and acceptance
1. P1. A reader asks for the best member of a group in a specific table. When the document explicitly identifies the members and the metric has a unique winner, return its printed name and cite membership, column and all competing values. Support English and Vietnamese. If the set or metric is unresolved, never promote the global maximum as a group result.
2. P1. A reader checks a comparative claim proposed by the interactive reader. When a cited structured row has peers, include relevant headers and competing rows in the evidence sent for review and in accepted citations. If the complete proof cannot fit, withhold that comparative claim. Leave unrelated factual answers alone.
3. P2. An operator can reproduce the 042 timeout case, assess missing evidence, see provider use and compare results against the local controls.

## Requirements
Respect selected sources, previous conversation semantics, cancellation, review, existing passage and citation bounds. Do not infer role from model spelling or use benchmark-specific answers. Do not send documents to new services. Preserve citation highlights. No automatic reindex.

## Success criteria
Positive fixtures return the exact winner with full, resolving proof. Ties, missing members, conflicting definitions and oversize proofs never produce a partial local answer. Check the public 042 regressions through Playwright with a 150 second ceiling. Report unresolved cases separately. No release or new paid API.
