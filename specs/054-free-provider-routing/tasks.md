# Free routing tasks
## Setup and foundation
- [X] T001 Trace credentials, metering, automatic routing, interactive review and tests in crates/web, crates/llm and crates/notebook.
- [X] T002 Add a failing zero-budget regression in crates/llm/src/metered.rs.
## US1
- [X] T003 [US1] Enforce free_only from crates/domain/src/settings.rs at metering, startup, server and menu boundaries including indexing and probes.
- [X] T004 [US1] Test stale choices and Auto privacy in crates/web/tests/ask.rs.
## US2
- [X] T005 [US2] Wire fixed Gemini and free GLM requests, GOOGLE_API_KEY and model selection with offline coverage.
- [X] T006 [US2] Reuse independent reading in crates/notebook/src/agent.rs for distinct pinned reviewers. Verify no candidate leak or unsupported approval.
## US3
- [X] T007 [US3] Enforce and test local quota windows in crates/llm and respect HTTP throttling.
- [X] T008 [US3] Compare reviewers on synthetic cases, document setup and limits, enable the local configuration and run cargo xtask check.
- [X] T009 [US2] Reproduce and block unsupported insertions in near-verbatim drafts in crates/notebook/src/agent/evidence.rs and verify before reviewer dispatch.
## US3 follow-up
- [X] T010 [US3] Exercise NVIDIA-only dev evaluation in agentic_eval, verify the 200-question command offline and document restarting from the next offset.

- [X] T011 [US3] Reproduce the failed embedding request, test explicit keyword evaluation and early index failure, then validate with a small public sample.

## Dependencies
Foundation first. Server restrictions precede enabling providers. Verify the complete flow last.
