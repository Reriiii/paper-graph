# MMLongBench-Doc Release 4.5 quickstart

Run from the workspace root. Use the official snapshot `d73f0dc0be7e0a2ff6a403d5fe65fcd96461f384` under `data/benchmarks/mmlongbench-doc/official`. Question IDs are zero-based positions in `data/samples.json`. The 100-question development cohort and 60-question holdout cohort use disjoint documents. These are diagnostic samples with coverage across evidence types and additional multi-page cases. Their distributions differ from the full benchmark. The smoke cohort contains one previously processed question for testing the provider path.

Start a loopback llama.cpp embedding server on port 8081 with alias `qwen3-embedding-0.6b-q8`. For a local generation run, also start a llama.cpp generation server on port 8080 with alias `qwen2.5-7b-instruct-q4-k-m`. Set `GROQ_API_KEY` in the process environment or workspace `.env` for the Groq run.

```powershell
cargo build -p notebook --example mmlong_eval
$cohorts = 'specs/010-benchmark-diagnostics'
$runner = 'target/debug/examples/mmlong_eval.exe'
& $runner groq "$cohorts/smoke-cohort.json" 'data/benchmarks/release-45-groq-smoke' 8081 1
& $runner local "$cohorts/dev-cohort.json" 'data/benchmarks/release-45-local-dev' 8081 8080 'qwen2.5-7b-instruct-q4-k-m'
& $runner report "$cohorts/dev-cohort.json" 'data/benchmarks/mmlongbench-doc/predictions.jsonl'
```

Each generation run needs a fresh output directory, with its parent already present. The final Groq argument caps outbound completion attempts, including failed requests and any notebook retry. The benchmark sends retrieved excerpts from the selected public PDF and the question to Groq. Embeddings run locally. The report reads the stored cohort and predictions offline. Its coverage counts include selected questions where extraction or generation yielded no prediction. Use the saved predictions for manual answer scoring. Official answer accuracy and F1 require a separate grading protocol.
