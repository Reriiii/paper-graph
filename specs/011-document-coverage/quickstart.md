# Release 5 document coverage

The coverage command processes one to eight consecutive pages in an isolated child. It returns the original PDF page numbers, text block counts, and an alphanumeric count for every selected page, including empty pages. A page is flagged as sparse when it has fewer than 32 alphanumeric characters in its extracted blocks. A non-sparse page may still omit a chart, table header, or other visual detail.

Run from the workspace root. For example, select pages 9 and 10 from the PDF used in the Release 4.5 smoke test.

```powershell
$pdf = 'data/benchmarks/mmlongbench-doc/official/data/documents/watch_d.pdf'
cargo run -p extract --example pdf_coverage -- $pdf 9 10
```

With the local OCR models installed, pass their directory as the final argument. Run a native and an OCR pass over the same pages to compare text coverage. These commands make no hosted inference calls.

```powershell
$models = Join-Path $env:LOCALAPPDATA 'paper-graph/ocr-v4'
cargo run --release -p extract --features ocr --example pdf_coverage -- $pdf 9 10 $models
```

Use a new invocation to retry or inspect another window. The command does not update the app database or merge recovered text into an imported source.
