# Answer reliability implementation plan

## Technical context
Stay in the Rust workspace. Keep AnswerSources, current model provider, evidence budgets, ready-source checks and app persistence. Put question and claim checks in notebook, with no web protocol or database migration. Extend the offline evaluator with versioned extraction and per-request observations. Keep baseline results immutable.

## Constitution check before and after design
I Rust only with no dependency changes. II Verify current citation bindings and filter invalid claims before publication. III Treat questions, documents and model output as data, use safe bounded parsing, never expose rejected drafts to the UI or production logs. IV Offline fixtures, red regressions, matched replay and quality gates. V Reuse existing modules. All checks pass at both stages. No complexity exceptions.

## Delivery
1. Gate incompatible claims and preserve supported claims. Retain bounded evidence recovery.
2. Capture benchmark attempt status and ordered page ranges separately from aggregate coverage.
3. Retain legacy scores alongside new normalized diagnostics. Verify with locally saved public data before merging.
4. Bound each new prose passage in ingest to adjacent physical pages, splitting at empty gaps. Keep the global offset table, section titles and existing resource limits. No schema or dependency change.
