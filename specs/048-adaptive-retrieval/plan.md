# Adaptive retrieval and evidence packing

## Summary
Preserve strong semantic results alongside lexical and reranked matches. Make the first read cover relevant parts of long passages, honor opted-in retrieval preferences and surface the timing of Auto selection.

## Technical context and structure
Rust 2024. Use existing crates/search/src/hybrid.rs, crates/notebook/src/agent and crates/web/src/api/health.rs, web chat settings, the metered clients and the local QASPER diagnostic. No schema changes or new dependencies.

## Constitution check
Before research and after design I–V pass. Safe Rust only. Preserve the SQL scope, original IDs, atomically grouped rows, bounded candidate pools, graph and comparison policies, supported refusal, citation validation and existing provider permissions. Test with offline doubles. Live experiments only use public QASPER papers in an isolated workspace.

## Complexity tracking
No exceptions. Reuse the existing model-selection timing and activity schema.
