# Reproduce targeted evidence recovery

The grounding fixture uses a scripted model. It checks accepted quotes, a formatting fallback, refusal, citation scope, and preservation of the first answer.

```powershell
cargo test -p notebook --test grounding targeted_grounding
```

Use the pinned MMLongBench-Doc snapshot. With the local generation server on port 8080 and local embedding server on port 8081, run the fixed cohort into a fresh directory.

```powershell
New-Item -ItemType Directory -Force data/benchmarks/release-7
cargo run -p notebook --example mmlong_eval -- local specs/013-targeted-recovery/benchmark-cohort.json data/benchmarks/release-7/recheck 8081 8080 qwen2.5-7b-instruct-q4-k-m
```

The cohort adds four explicit compound questions to the seven Release 6 control questions. Each output includes the final cited pages and the number of source preview events. Multiple preview events can also indicate an ordinary refusal retry or restoration of first-pass citations.

## Whole-document recovery check

Use a fresh probe directory. The probe indexes the original PDF, uses a two-passage budget for this diagnostic, verifies that final citations resolve, and saves both source preview batches.

```powershell
cargo build -p extract --example pdf_coverage
cargo build -p notebook --example ingestion_probe
$pdf = 'data/benchmarks/mmlongbench-doc/official/data/documents/watch_d.pdf'
$sha = (Get-FileHash -Algorithm SHA256 -LiteralPath $pdf).Hash.ToLowerInvariant()
$out = 'data/benchmarks/release-7'
$run = "$out/watch-recheck"
$question = 'Where does the guide say to check for a firmware update in Huawei Health, and how do you add a favorite card on the watch?'
& target/debug/examples/ingestion_probe.exe $pdf $sha target/debug/examples/pdf_coverage.exe '-' $run $question
if ($LASTEXITCODE -ne 0) { throw 'Ingestion failed' }
& target/debug/examples/ingestion_probe.exe answer $run 8080 8081 2 "$out/watch-recheck-events.json" $question
```
