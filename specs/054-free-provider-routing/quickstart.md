# Verify
Run `cargo xtask check` from the workspace root for offline fixtures, formatting, strict Clippy, workspace tests, SSR and WASM checks. See [configuration](../../docs/configuration.md#free-only-mode) before enabling accounts.

## Optional 200-question public dev diagnostic

From the repository root with an unbilled NVIDIA account, run this in PowerShell.

```powershell
cargo run --locked -p notebook --example agentic_eval -- --chat --free-nvidia --offset 600 --limit 200 --timeout 180
```

This sends public QASPER dev v0.3 text to NVIDIA only. It reads `NVIDIA_API_KEY` from the environment or the root `.env`. NVIDIA Super reads and reviews. NVIDIA embeds and reranks. This separate test uses the default single-provider chat policy, not the Groq reviewer experiment. No private library, images or paid fallback. The account owner must verify billing. The timeout applies separately to each paper's indexing and each question.

The sample is questions 601–800 in the CLI's sorted paper order. Each invocation creates a new `data/benchmarks/qasper/runs/dev-600-200-<timestamp>` directory for these arguments. It writes `results.jsonl` and refreshes `summary.json` after each case. Errors and timeouts contribute zero to full-slice F1. A nonzero exit can mean some questions failed even if all were processed. F1 measures overlap with annotations and cannot certify factual correctness.

After an interruption, check `processed` in that run's summary and the complete lines of `results.jsonl`. For N completed records below 200, use offset 600 + N and limit 200 − N. Keep both directories. The second summary covers only the remaining slice. For a single comparable report use a complete uninterrupted run.

## Optional synthetic network tests

Run only after confirming the selected account is free. The generation test also requires a free NVIDIA account. Both use temporary databases. The comparison tests a fixed draft against a real reviewer. The generation test uses a real reader and a second document outside the authorized scope.

From the repository root in PowerShell, compile and run the new executable here so it reads the local server's `.env`. Change `groq` to `gemini`, `nvidia` or `glm` to select another confirmed reviewer. Do not put credentials on the command line.

```powershell
cargo test --locked -p paper-graph --features ssr --test ask --no-run
if ($LASTEXITCODE -ne 0) { throw "Build failed" }
$env:PAPER_GRAPH_FREE_REVIEW = "groq"
$suite = Get-ChildItem target/debug/build/paper-graph/*/out/ask-*.exe |
    Sort-Object LastWriteTime -Descending |
    Where-Object { (& $_.FullName --list) -match 'free::live::generate_and_review' } |
    Select-Object -First 1
& $suite.FullName --ignored --exact free::live::compare_free_reviewers --nocapture
& $suite.FullName --ignored --exact free::live::generate_and_review --nocapture
```

One comparison uses up to ten reviewer calls with a 31-second pause between non-NVIDIA cases. The added-detail case must stop locally with zero review calls. A service error stops the run. A rejected draft only counts as correct for a negative case. Record completed cases separately from service errors. Each executable has its own quota counters.
