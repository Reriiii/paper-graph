# Release 7 implementation plan

Reuse the adaptive retrieval module in search and the numbered-part checks in notebook. Return missing part indices from validation. Resolve indices into bounded user query clauses and use scoped keyword retrieval, preserving cited anchors. Use the existing bounded answer retry. Restore first-pass previews when returning the first answer alone.

## Constitution check

I and V use the existing Rust workspace and dependencies. II preserves citation IDs, validation, and source scope. III excludes model-produced missing text from search and bounds query and response sizes. IV adds offline regression fixtures and an opt-in local benchmark.

## Recovery acceptance

Keep first-pass citation markers stable during follow-up. Ask the reader to quote only the missing parts. Require new source citations and verify quotations against the passage text. For a single missing part, accept a copied line from a malformed list only if it exactly matches text in the sole newly cited passage. Merge accepted additions with the first-pass text and preserve its original citations. Record the first and recovered source previews on a whole-PDF diagnostic with an explicit passage budget. Rerun the unchanged public benchmark cohort at the default budget.
