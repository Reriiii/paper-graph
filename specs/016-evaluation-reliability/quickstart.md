# Offline benchmark verification

Use the repository root and local public benchmark snapshots. These examples use a fresh directory so they cannot overwrite previous runs. Building requires the pinned Rust toolchain and a populated Cargo cache.

```powershell
$env:CARGO_BUILD_JOBS = '1'
$env:RUST_TEST_THREADS = '2'
cargo test --offline -p notebook --example benchmark_prepare --example mmlong_eval
cargo build --offline -p notebook --example benchmark_prepare --example mmlong_eval
$d = 'data/benchmarks'
$s = "$d/kaggle-suite"
$out = New-Item -ItemType Directory -Path "$s/recheck-$([guid]::NewGuid())"
$prepare = 'target/debug/examples/benchmark_prepare.exe'
& $prepare qasper "$d/qasper/predictions.jsonl" "$out/qasper.jsonl" "$d/qasper/qasper-test-v0.3.json"
& $prepare qasper "$s/groq-qasper-paired/matched-results.jsonl" "$out/gptoss.jsonl" "$d/kaggle-qwen38-pilot/pilot-gold.json"
& $prepare qasper "$s/groq-qasper-paired/qwen38-matched-results.jsonl" "$out/qwen38.jsonl" "$d/kaggle-qwen38-pilot/pilot-gold.json"
& $prepare scholar "$d/scholarqabench/rubric-inputs/paper-graph.jsonl" "$out/scholar-app.jsonl" "$d/scholarqabench/cases.json"
& $prepare scholar-audit "$d/scholarqabench/citation-diagnostic-results.jsonl" "$out/scholar-audit.jsonl" "$d/scholarqabench/cases.json"
& $prepare mmlong "$s/mmlong-v2/mmlong-text/predictions.jsonl" "$out/mmlong.jsonl" "$d/mmlongbench-doc/official/data/samples.json"
```

Use the published QASPER v0.3 scorer on each scoring copy and its matching manifest. For example, with the external scorer environment already cached locally, run the following.

```powershell
$env:PYTHONUTF8 = '1'
uv run --offline --no-project --python 3.12 "$d/qasper/qasper_evaluator.py" --gold "$d/qasper/qasper-test-v0.3.json" --predictions "$out/qasper.jsonl"
```

Repeat with each 20-row pilot and its pilot gold. Report only Answer F1 for raw provider replays without paragraph IDs. Keep the original outputs for comparison. Use the same protocol on both sides. The researcher must explicitly select the prepared copy, since historical Kaggle notebook scores use older export logic.

For Scholar-CS, use the paper-graph raw answers and citations or the archived per-system JSONL. Strict scholar mode rejects the archived pair. Audit mode preserves its unresolved entries for inspection. Inspect the sentence links before any attribution grading. Neither source resolution nor a sentence boundary check measures entailment.

For MMLongBench-Doc, prepare the raw predictions, never joined rows from scored-results.json. Use the same official samples order as the run. A dashboard should display the answerable and abstention counters separately. The direct equality diagnostic does not estimate official Accuracy or F1. For page diagnostics on a matching native-text cohort, use the [runner report command](../010-benchmark-diagnostics/quickstart.md). See [results](results.md) for the frozen replay.
