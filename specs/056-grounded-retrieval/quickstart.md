# Validation

From the repository root run `cargo xtask check` for offline fixtures, strict Clippy, tests, server and WASM. Run the evaluation example tests separately.

```powershell
cargo test --locked -p notebook --example agentic_eval
cargo test --locked -p notebook --example agentic_eval compare_local_retrieval_offline -- --ignored --nocapture
```

The second command requires the unmodified public QASPER dev v0.3 corpus in `data/benchmarks/qasper`. It compares keyword and sparse retrieval for offsets 600–799 on the same scoped text index without a model service. A hit means at least one returned character interval overlaps a reference paragraph. The comparison counts questions, including cases where neither method finds evidence. It does not measure answer quality.

## Optional live evaluation

With confirmed free NVIDIA access, the following command sends **public QASPER text** to NVIDIA Super for reading and reviewing. Retrieval and ranking stay local.

```powershell
cargo run --locked -p notebook --example agentic_eval -- --chat --free-nvidia --local-retrieval --offset 600 --limit 200 --timeout 180
```

Replace `--local-retrieval` with `--keyword` for the keyword control, or omit it to start with NVIDIA search. An embedding outage during indexing switches that run to local retrieval for the current and remaining papers. Other indexing errors stop the free run. A query or ranking outage can switch a single question to local processing. `run.json` records the initial configuration. Check `Index local fallback` in `events.jsonl`, `local_sparse` and `local_rerank` in `results.jsonl`, and the `local_questions` and `local_reranks` counters. A timeout or service error still counts as incomplete.

To repeat just the seven diagnostic cases, use the same command with `--limit 1` and offsets 604, 644, 663, 673, 695, 713 and 765 separately. For the synthetic API regression follow the [free reviewer instructions](../054-free-provider-routing/quickstart.md) with the confirmed Groq account. Keep the real-service runs separate from the offline tests.

See [Chat settings and example lookups](../../docs/configuration.md#free-only-mode) and [results](results.vi.md).
