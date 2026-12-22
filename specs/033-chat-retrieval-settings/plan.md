# Plan
## Technical context
Rust, Leptos, Axum, SQLite on 032. Reuse named indexes, the metered clients and ingestion batches.

## Constitution check before research
I–V pass. No new dependency, unsafe code or unverified answer path. Keep typed server checks, source boundaries and offline tests.

## Design
Use a typed chat override in request-local retrieval settings. Dispatch to existing clients by allowlisted model. Preserve default settings and provider boundaries for non-chat work. Use scoped checks before explicit index builds, report missing passages without loading their text for counts and save options in answer activity.

## Constitution check after design
I–V pass. Verify default compatibility, isolation, routing and data handling with offline tests, cargo xtask check and Playwright in an isolated public workspace. No complexity exceptions.
