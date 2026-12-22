# Implementation plan

## Summary
Harden the Rust notebook approval path, cap wasted hosted generation retries, feed real failures into Auto, and improve retrieval of numbered and Vietnamese evidence. Leave saved answers and source data intact.

## Technical context
Rust workspace with existing Leptos, SQLite FTS5, Tokio and typed model adapters. Add a backward-compatible relaxed flag to SearchResponse so the search page can explain wider matches. No new libraries or model credentials.

## Constitution check
Before research and after design, I–V pass. Rust only, reviewer and source snapshots retained, no broadened scopes or file access, fixture regressions and focused changes in existing crates.

## Structure and design
- notebook validates the actual claim before approval and avoids identical reviews. Prefer explicit table/figure labels within authorized passages.
- llm distinguishes chat retry limits from batch operations. web uses the configured Auto order with Cohere and cools down failed readers. No transparent replay of an existing conversation.
- search retries zero-hit unquoted keyword requests with normalized terms and filtered question keywords. Keep snippets bound to source coordinates.
- Run quality checks and isolated Playwright comparisons. Record exceptions and latency before changing model defaults.

## Complexity tracking
No new native code, migrations, external APIs or processes.
