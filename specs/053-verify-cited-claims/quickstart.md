# Offline checks
Run `cargo xtask fixtures`, then `cargo test --locked -p paper-graph --features ssr --test ask cited_claim` and `cargo test --locked -p notebook --test grounding --test analysis`. Finish with `cargo xtask check`. Compare the saved assistant turn and streamed output for each refusal, accepted paraphrase and review failure. No live credentials are needed.

## Local reviewer experiment
The synthetic inputs are in cases.json and holdout.json. Only candidate, evidence and question are model input, encoded in that order as one compact JSON user message. Use REVIEW_CITED from crates/notebook/src/ask/review.rs as the system message and its JSON schema as the response format. The recorded run used Ollama qwen3:8b, /api/chat, think false, temperature 0 and num_predict 512. Join observations.json by id. Compare response.supported (model verdict) and accepted (after server checks) with expected. These observations are separate from the scripted integration tests.
