# 041 Recover PDF evidence

Branch 041-recover-pdf-evidence from 040. Follow the investigation in docs/qa-tables-figures.vi.md.

## Acceptance

- P0. Operators can tell whether extraction found tables and series and where an HTTP generation stalled, including retries. Logs must not contain credentials, source text, questions, or answers.
- P1. A reader asking for the best result among a named group gets evidence for membership, the metric and the matching row. Recover regular numeric tables from positions even when native reading order breaks cells. Never silently change groups, resolve ties or invent missing cells.
- P2. For multi-panel line charts, recover linked panel names and comparable values only when the geometry can be verified. Keep both the original caption and page. For other figures route a supported unambiguous request to the configured local reader. No automatic external image upload.
- Use the existing reprocess flow on isolated public PDFs. Keep sources and historical citation snapshots. Report what changed in extraction, what is answerable, what is rejected and what remains unverified.

## Success criteria

Offline positive and adversarial tests, workspace gate, and Playwright verification of reindexed public sources. Treat known AirQA cases as regressions only. Preserve limits, scope, citation validation and failure handling. No new provider or paid benchmark.
