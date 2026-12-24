# Implementation plan for 047

## Summary

Recover labelled rows for side-by-side panels and compare all matching rows with exact decimal arithmetic. Promote first-person dataset attribution and validate evidence before review. Route uniquely located, labelled two-series differences through the existing opt-in page verifier.

## Technical context and structure

Rust 2024. crates/extract uses the existing bounded PDF worker, positioned spans and TableRow blocks. crates/notebook reuses ordered_body, AnswerSources, the agent's excerpt IDs, page_snapshot and ImageVerifier. crates/domain and crates/web label visual activity. No migrations or new dependencies.

## Constitution check

Before research and after design, I–V pass. All application logic stays in Rust. Bind every result to authorized stored evidence. Reject untrusted malformed rows, indices and numbers without panics. Preserve file limits, scoped snapshots, verification, provider consent and offline doubles. Reuse existing interfaces.

## Complexity tracking

No new exception. No new service or data destination.
