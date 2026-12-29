# Plan · 051
## Summary
Use a Rust notebook example to run a deterministic, bounded QASPER dev text slice. Invoke AskService::run with one ready source, the same interactive policy as chat 050. Keep the old experiment command intact. Use Playwright CLI exclusively for live application verification.
## Technical context
Reuse chunking, provider clients, in-memory SQLite, stage events, timing capture and the agentic scorer. Reuse the same answer and evidence scoring for recorded Playwright responses. No UI, server or installed data changes.
## Constitution check
I Safe Rust, no new dependencies. II Project verbatim citations to source paragraphs, report mapping errors. III Only public fixed corpus, trusted model selection, no credentials or arbitrary provider bodies in logs. IV Offline tests for limits, failures, F1 and citation alignment. V Existing notebook example layer, no new service.
## Structure
crates/notebook/examples/agentic_eval/chat.rs and shared scoring helpers, example registered for workspace tests. Write generated files only to ignored data/benchmarks.
## Complexity
No exceptions.
