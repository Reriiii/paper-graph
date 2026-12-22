# Review the same 19 questions
Run offline tests with `cargo test -p notebook --test grounding agentic::`.
With NVIDIA_API_KEY set privately, the following opt-in commands send public QASPER text
to NVIDIA and score the saved answers. Use a clean directory for each build.

```sh
cargo run -p notebook --example agentic_eval -- 43 6 6200 decision-review
cargo run -p notebook --example agentic_score -- 43 6 --timings --quotes data/benchmarks/027-eval/decision-review-43-6.jsonl
```

Check decision_review timing, diagnostics, and missing IDs. The 026 control is the
archived Recovery first pass on exactly these IDs. Reproduce it with the recovery mode
in a separate working directory. Do not mix isolated retries into the first pass.

The [results](results.md) use the original benchmark build. Later builds also
print the deep-review handoff and summarize reviewer routes in the scorer.
The optional review now has its own [deadline](contracts/decision.md).
