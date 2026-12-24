# Implementation plan for 046

## Summary

Move chunking ahead of metadata and enable early results only in explicit keyword search. Share short-lived NVIDIA deployment failures with Auto. Extend the existing verified document path for single-source answers before reader selection.

## Technical context and structure

Stable Rust 2024 workspace. crates/ingest runs durable jobs. crates/search uses existing FTS and scope filters. crates/web wires health checks, Auto and the activity view. crates/notebook validates first-page evidence. No new network destinations, tables or dependencies.

## Constitution check

Before research and after design, I–V pass. Rust only. Require real in-scope citation spans. Preserve parser limits and provider consent. Cover ordering, recovery, local answers and abstention offline. Reuse the queue, probe cache and validation paths.

## Complexity tracking

The first live batch was still pending after a minute despite a subsequent degraded probe. Limit automatic NVIDIA passage batches to 15 seconds each. Treat timeouts separately from deployment failures, with the same 60 second pause. Explicit preparation retains its provider timeout.

No exceptions.
