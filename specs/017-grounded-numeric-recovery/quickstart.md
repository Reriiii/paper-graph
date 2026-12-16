# Verify grounded quantitative recovery

Use the pinned Rust toolchain from the repository root. The synthetic grounding tests need no network or credentials.

```powershell
$env:CARGO_BUILD_JOBS = '1'
$env:RUST_TEST_THREADS = '2'
cargo test --offline -p notebook grounding_
```

For the optional replay, use the saved public QASPER prompts under `data/benchmarks/kaggle-qwen38-pilot/requests.jsonl`, its two `results/*.results.jsonl` files and the two `*matched-results.jsonl` files under `data/benchmarks/kaggle-suite/groq-qasper-paired`. The test reads local files only. It rejects mismatched source order and duplicated or missing response IDs.

```powershell
cargo test --offline -p notebook --lib frozen_validation_replay -- --ignored --nocapture
```

There should be 80 output lines beginning REPLAY. Each contains the provider arm, question ID, question, final answer, outcome and citation count. Keep traces in ignored local storage. To verify Answer F1, prepare each model's 20 final answers using the [QASPER application export](../016-evaluation-reliability/quickstart.md). Use the validated text as predicted_answer and raw_answer, the outcome as recorded and an empty predicted_evidence list. Score with the 20-case pilot gold. Omit evidence F1 because paragraph labels were not exported.

The original baseline used the same test harness calling the previous validator on 9d189de, before the new optional question argument. The saved paired exports and scores are described in [results](results.md).
