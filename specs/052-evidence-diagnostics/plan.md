# Plan · 052
## Summary
Extend notebook's agentic_eval --chat diagnostic on 051 and add a separate offline --compare command. Keep the original chat policy and existing experimental scorer. No web changes.
## Technical context
Rust 2024 workspace. Reuse tokio task-scoped experiment diagnostics and search::hybrid::observe_ranks, serde_json, QASPER document projection, trusted local image verifier, stub providers and existing scoring. Explicit dev resources only, no network as part of tests. Keep generated files under ignored data/.
## Constitution check before research
I Rust only, no dependencies. II Verbatim evidence and authorized images only, no model-answer changes. III Bounded resources, no symlinks, no secrets. IV Synthetic acceptance tests. V Existing modules suffice.
## Design and post-design check
US1 instrument exact fitted windows in agent.rs and pre-truncation in hybrid.rs, classify using corpus spans after inference in agentic_eval. US2 reuse Figures in the example and optional reviewed text for searchable rows. US3 compare saved files by identity in the same example. No new provider or scoring dependency. Principles I–V pass again.
## Complexity tracking
None.
