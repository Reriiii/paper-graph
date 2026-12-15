# Release 7 implementation plan

Reuse the adaptive retrieval module in search and the numbered-part checks in notebook. Return missing part indices from validation. Resolve indices into bounded user query clauses and use scoped keyword retrieval, preserving cited anchors. Use the existing bounded answer retry. Prefer the retry only when it retains all previously validated parts and adds a validated part. Restore first-pass previews when returning the first answer.

## Constitution check

I and V use the existing Rust workspace and dependencies. II preserves citation IDs, validation, and source scope. III excludes model-produced missing text from search and bounds query and response sizes. IV adds offline regression fixtures and an opt-in local benchmark.
