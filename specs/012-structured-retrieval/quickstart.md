# Reproduce the Release 6 checks

Use the pinned MMLongBench-Doc files and the local Qwen generation and embedding servers on ports 8080 and 8081. Use a fresh output directory for each run.

```powershell
cargo build -p notebook --example mmlong_eval
cargo build -p extract --features ocr --example pdf_coverage
$runner = 'target/debug/examples/mmlong_eval.exe'
$worker = 'target/debug/examples/pdf_coverage.exe'
$cohorts = 'specs/012-structured-retrieval'
$out = 'data/benchmarks/release-6'
$model = 'qwen2.5-7b-instruct-q4-k-m'
& $runner local "$cohorts/table-cohort.json" "$out/table-recheck" 8081 8080 $model
& $runner local "$cohorts/matched-cohort.json" "$out/native-recheck" 8081 8080 $model

$pdf = 'data/benchmarks/mmlongbench-doc/official/data/documents/asdaaburson-marstellerarabyouthsurvey2014-140407100615-phpapp01_95.pdf'
$models = Join-Path $env:LOCALAPPDATA 'paper-graph/ocr-v4'
$extraction = & $worker extract-window 11 11 $models $pdf --max-file-bytes 50000000 --max-pages 500 --max-text-bytes 52428800
if ($LASTEXITCODE -ne 0) { throw 'Survey extraction failed' }
$path = Join-Path (Get-Location) "$out/survey-recheck-extraction.json"
[IO.File]::WriteAllText($path, ($extraction -join "`n"))
& $runner local-extracted "$cohorts/chart-cohort.json" "$out/survey-recheck" 8081 8080 $model $path
```

The chart command supplies the annotated page for diagnosis and preserves its original page number. Use the whole-document control to assess changes to ordinary retrieval.
