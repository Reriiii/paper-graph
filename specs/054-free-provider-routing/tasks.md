# Free routing tasks
## Setup and foundation
- [ ] T001 Trace credentials, metering, automatic routing, interactive review and tests in crates/web, crates/llm and crates/notebook.
- [ ] T002 Add a failing zero-budget regression in crates/llm/src/metered.rs.
## US1
- [ ] T003 [US1] Enforce free_only from crates/domain/src/settings.rs at metering, startup, server and menu boundaries including indexing and probes.
- [ ] T004 [US1] Test stale choices and Auto privacy in crates/web/tests/ask.rs.
## US2
- [ ] T005 [US2] Wire fixed Gemini and free GLM requests, GOOGLE_API_KEY and model selection with offline coverage.
- [ ] T006 [US2] Reuse independent reading in crates/notebook/src/agent.rs for distinct pinned reviewers. Verify no candidate leak or unsupported approval.
## US3
- [ ] T007 [US3] Enforce and test local quota windows in crates/llm and respect HTTP throttling.
- [ ] T008 [US3] Compare reviewers on synthetic cases, document setup and limits, enable the local configuration and run cargo xtask check.
## Dependencies
Foundation first. Server restrictions precede enabling providers. Verify the complete flow last.
