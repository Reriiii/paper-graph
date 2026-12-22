# QASPER development provider comparison

- [Retrieval results in Vietnamese](providers-5dev/report.vi.md) and [metrics](providers-5dev/summary.csv)
- [Audited reader results in Vietnamese](qa-5dev/report.vi.md), [first pass](qa-5dev/summary.csv), [paired comparisons](qa-5dev/paired.csv) and [one retry](qa-5dev/retry/summary.csv)

This archive accompanies the [evidence diagnostics](../results.md) at commit `580f8dc`. The five-paper comparison used a separate runner. Its patch applies to a copy of the original example so the normal evaluator and application stay unchanged. It fixes the development slice, reads five ranked paragraphs in source order and uses the same NVIDIA Super reader and reviewer throughout. The retrieval calls were made separately. Reader latency excludes those API calls.

## Reproduce the experiment

Use a fresh Windows checkout and PowerShell. Follow the [dataset instructions](../quickstart.md) and use only the public QASPER dev file. The live commands send questions and paper text to providers and can consume quota. Export `COHERE_API_KEY` and `GOOGLE_API_KEY` for retrieval, use `cf auth login` for Cloudflare Workers AI, and export `NVIDIA_API_KEY` for the reader. The retrieval helper uses Windows PowerShell, the `cf` CLI and `curl.exe`. The Rust examples read environment variables directly.

### Build once

```powershell
$pilot = "specs/029-evidence-diagnostics/pilot"
$examples = "crates/notebook/examples"
$bin = Join-Path $PWD "target/debug/examples"
$root = "data/benchmarks/029-eval"
$qa = "$root/qa-5dev"
$retrieval = "$root/providers-5dev"
$sha = (Get-FileHash data/benchmarks/qasper/qasper-dev-v0.3.json).Hash
if ($sha -ne "2ae7ee62a65b1c4225791c70de80c2aad4e8998cf1fd4f09a53103db4f21af93") { throw "Unexpected corpus" }
if (Get-ChildItem "$examples/provider_*.rs") { throw "Use a fresh checkout" }
Copy-Item "$pilot/src/*.rs" $examples
Copy-Item "$examples/agentic_eval.rs" "$examples/provider_pilot.rs"
git apply "$pilot/src/provider_pilot.patch"
if ($LASTEXITCODE) { throw "Pilot patch failed" }
cargo build --locked -p notebook --example provider_pilot --example agentic_score --example provider_qa --example provider_check --example provider_retrieval --example provider_summary
if ($LASTEXITCODE) { throw "Build failed" }
New-Item -ItemType Directory -Force -Path target/provider-compare,$qa,$retrieval | Out-Null
```

### Retrieve and rerank

Cache files are keyed by mode and paper position. Start with an empty `target/provider-compare` for a fresh trial. Resume the same trial after a rate limit by rerunning this block with the existing cache. The first three modes embed the papers and questions. The last three rerank the top ten candidates. The report mode reads the saved rankings.

```powershell
Push-Location target/provider-compare
try {
    foreach ($mode in 'cf','co','gg','single','cor','cfr') {
        & "$bin/provider_retrieval.exe" $mode
        if ($LASTEXITCODE) { throw "Failed mode $mode" }
    }
    $rows = & "$bin/provider_retrieval.exe" report
    if ($LASTEXITCODE) { throw "Retrieval report failed" }
    'kind,paper_index,question_index,model,gold,hits1,hits3,hits5,hits10,rr10' | Set-Content metrics.csv -Encoding ascii
    $rows | Where-Object { $_ -like 'metric,*' } | Add-Content metrics.csv -Encoding ascii
    'kind,paper_index,question_index,gold,rrf10,rrf20,rrf30,rrf50,union_size,union_hits' | Set-Content depth.csv -Encoding ascii
    $rows | Where-Object { $_ -like 'depth,*' } | Add-Content depth.csv -Encoding ascii
    & "$bin/provider_summary.exe" | Set-Content summary.csv -Encoding ascii
    if ($LASTEXITCODE) { throw "Retrieval summary failed" }
} finally { Pop-Location }
Copy-Item target/provider-compare/metrics.csv,target/provider-compare/depth.csv,target/provider-compare/summary.csv $retrieval
```

### Run the reader and score the first pass

Each arm appends attempts and saves successful predictions. An incomplete arm exits with an error. Keep the attempts even if indexing failed for all five papers. The original NVIDIA arm had zero predictions, so it only has an availability assessment.

```powershell
$arms = 'retrieved','keyword','pilot-single','pilot-cor','pilot-rrf','pilot-cfr','pilot-cf','pilot-co','pilot-gg'
foreach ($name in $arms) {
    $mode = "route-reader-$name"
    $base = "$qa/dev/$mode-0-5"
    & "$bin/provider_pilot.exe" 0 5 600 --split dev $mode 2> "$qa/$name.log"
    if ($LASTEXITCODE) { Write-Warning "Incomplete $mode, inspect attempts" }
    & "$bin/agentic_score.exe" 0 5 --split dev --attempts "$base.attempts.jsonl" | Set-Content "$qa/$name.attempts.txt" -Encoding ascii
    if ($LASTEXITCODE) { throw "Invalid attempts for $name" }
    if ((Get-Item "$base.jsonl").Length -eq 0) { continue }
    $opts = @()
    if ($name -like 'pilot-*') { $opts = @('--against',"$qa/dev/route-reader-keyword-0-5.jsonl") }
    & "$bin/agentic_score.exe" 0 5 --split dev --spans --timings --replay @opts "$base.jsonl" | Set-Content "$qa/$name.score.txt" -Encoding ascii
    if ($LASTEXITCODE) { throw "Scoring failed for $name" }
}
& "$bin/provider_qa.exe" $qa
& "$bin/provider_check.exe" $qa
```

The CSV tools summarize the keyword and seven cached arms. Compare any successful NVIDIA rerun separately using the same scorer. `provider_check` verifies the five selected paragraphs against delivered spans and compares identical evidence windows. For the retry analysis preserve the entire first pass, run the same executable with copies of the first-pass checkpoints and cache in a separate working directory, and score the updated checkpoints. Retain the original first-pass selection logs for validation. Never combine different executable or dataset hashes.

The CSV files contain numeric results, question and paper IDs, model labels and outcomes. Keep credentials, local caches, provider responses, traces and corpus files outside version control.
