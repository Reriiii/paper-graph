# Offline checks
Run `cargo xtask fixtures`, then `cargo test --locked -p paper-graph --features ssr --test ask cited_claim` and `cargo test --locked -p notebook --test grounding --test analysis`. Finish with `cargo xtask check`. Compare the saved assistant turn and streamed output for each refusal, accepted paraphrase and review failure. No live credentials are needed.
