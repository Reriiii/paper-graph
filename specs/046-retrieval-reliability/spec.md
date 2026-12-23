# Reliable retrieval and efficient answers

Branch 046-retrieval-reliability • 2026-12-23 • Proposed

## User Scenarios & Testing

### User Story 1 — Search while enrichment is pending (P1)

A reader needs to find text as soon as a PDF has been split into searchable passages. Hold remote metadata lookup open and verify that keyword search returns the matching passage in its own topic. A failed or unprocessed document must stay excluded.

### User Story 2 — Recover from unavailable embeddings (P1)

A researcher needs to know which search actually ran. Simulate a temporarily degraded provider and check that repeated imports avoid redundant calls, prepared alternatives remain usable in Auto, and keyword search remains available. A user can explicitly retry without waiting for automatic recovery.

### User Story 3 — Answer simple questions locally (P1)

With one ready source, ask for the author count or a printed caption. Verify the answer against stored passages without waiting for a hosted reader or reviewer. With multiple sources, ambiguous wording or unsupported names, require normal retrieval or abstention.

### Edge Cases

The default source selection can change between turns. A partial vector index must never be treated as complete. A missing key must not authorize transmission to another provider.

## Requirements

- FR-001 Make extracted body passages searchable during optional enrichment without bypassing topic or source filters.
- FR-002 Bound repeated calls to a degraded embedding deployment and allow recovery. Preserve explicit user choices, saved vectors and provider consent.
- FR-003 Show the effective search mode and a recovery action when Auto falls back to keywords.
- FR-004 For an unambiguous author-count request require complete corroboration on the first page and a resolvable citation. Avoid redundant reading and review for verified local answers.
- FR-005 Resolve a single eligible source for local questions even in All sources. Keep dynamic conversations dynamic.

## Success Criteria

A held metadata lookup permits one scoped keyword hit and zero cross-topic hits. A second import during confirmed downtime makes zero further calls to that deployment. An available prepared alternative wins over keywords. A verified single-source author count and caption each use zero hosted calls. Ambiguous and unsupported requests produce zero fabricated citations.

## Assumptions

045 provides the baseline. No new provider, extra automatic sharing, changes to benchmark labels, general reviewer bypass or table and chart reconstruction.
