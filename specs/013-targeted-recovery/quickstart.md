# Reproduce targeted evidence recovery

The grounding fixture runs locally with a scripted model. It covers a successful follow-up, a follow-up that loses a previously supported part, and a follow-up that refuses.

```powershell
cargo test -p notebook --test grounding targeted_grounding
```

Use the pinned MMLongBench-Doc snapshot. With the local generation server on port 8080 and local embedding server on port 8081, run the fixed cohort into a fresh directory.

```powershell
New-Item -ItemType Directory -Force data/benchmarks/release-7
cargo run -p notebook --example mmlong_eval -- local specs/013-targeted-recovery/benchmark-cohort.json data/benchmarks/release-7/recheck 8081 8080 qwen2.5-7b-instruct-q4-k-m
```

The cohort adds four explicit compound questions to the seven Release 6 control questions. Each output includes the final cited pages and the number of source preview events. Multiple preview events can also indicate an ordinary refusal retry or restoration of first-pass citations.
