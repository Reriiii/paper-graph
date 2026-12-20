# Smoke protocol

Use public QASPER v0.3 under `data/benchmarks/qasper/qasper-dev-v0.3.json`. The upstream [train and dev archive](https://qasper-dataset.s3.us-west-2.amazonaws.com/qasper-train-dev-v0.3.tgz) contains both development files. Supply NVIDIA_API_KEY through the environment. Only use public inputs.

Run the first paper in sorted development order. Build once and use the same executable for all arms. Run sequentially. The examples log progress on stderr.

```powershell
cargo build -p notebook --example agentic_eval --example agentic_score
$dir = "data/benchmarks/029-eval/dev"
foreach ($arm in 'retrieved', 'keyword', 'reference', 'full') {
    & target/debug/examples/agentic_eval.exe 0 1 900 --split dev "route-reader-$arm"
    & target/debug/examples/agentic_score.exe 0 1 --split dev --attempts "$dir/route-reader-$arm-0-1.attempts.jsonl"
}
& target/debug/examples/agentic_score.exe 0 1 --split dev --spans --replay --against "$dir/route-reader-keyword-0-1.jsonl" "$dir/route-reader-reference-0-1.jsonl"
```

A failed index can leave an empty predictions file. Inspect the attempts report first. Only compare completed pairs. Preserve failed runs and both JSONL files when archiving. The evaluator resumes saved rows only if identity matches. For a different build archive the old directory before rerunning.

The baseline uses the first 32 excerpts of the standard initial window. The keyword arm only uses FTS5, with the same window policy. If retrieval returns no relevant hits, the normal initial window starts in document order. Inspect the selected stage in replay. Full and reference use untruncated source paragraphs in document order, removing overlapping passage prefixes. Every arm runs the audited reader with no subsequent investigation or extra tools. Neither the full agent nor answer accuracy on unseen papers is measured here.

Report both the first attempt and final coverage. A full-slice score counts every absent prediction as zero, including excluded items. Use paired_n for matched completions and the status report to explain missing rows. Never infer statistical significance from one paper.
