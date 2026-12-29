# Verify
Run `cargo xtask check` from the workspace root for offline fixtures, formatting, strict Clippy, workspace tests, SSR and WASM checks. See [configuration](../../docs/configuration.md#free-only-mode) before enabling accounts.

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
