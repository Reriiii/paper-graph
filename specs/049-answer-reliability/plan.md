# 049 · Source resolution and answer reliability
## Context and design
Rust workspace, SQLite and existing NVIDIA agent. Scope is server-side interactive chat. Add titles to the ready snapshot in store, resolve a per-turn subset in notebook before retrieval, reuse the current refusal path. Resolve follow-ups via live citations. Review independent claim-to-excerpt mappings within the existing reader/reviewer loop. Compare Cohere with protected semantic order and passage clipping before changing retrieval defaults.
## Constitution check
Keep topic boundaries and final snapshot check, exact citation matching, untrusted text separation, disabled network in CI, existing quotas, timeouts and fallback. Safe Rust only. No new dependency, database migration, credentials, permanent source override, UI or public protocol change. No private source text or provider responses in git.
## Verification
Failing fixtures first for ambiguity, provenance and polarity, plus positive controls. Replay cached public diagnostics separately from new live Playwright samples. Format, lint, workspace tests. See quickstart.md.
