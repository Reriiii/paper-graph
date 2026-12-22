# Implementation plan

Rust workspace on 033. Extend ChatRetrieval with optional NVIDIA supervisor and synthesis model choices. Set the interactive AgentOptions reviewer, change only the synthesis request in resolve_stall, and reuse existing activity and drafts. Use a fixed-input server function with bounded calls to the metered clients. Present per-model results in an accessible Leptos panel with a manual refresh.

## Constitution before and after design
I–V pass. No new dependencies or unsafe code. Keep current validation, privacy boundaries and deployment. Offline tests use stubs. Headless browser checks use a separate public workspace.
