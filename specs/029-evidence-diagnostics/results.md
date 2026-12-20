# Evidence diagnostics

## Archived replay

All 53 saved rows (27 distinct test questions) replayed without modifying any answer. Missing attempts score zero on the full slice. Each row below shows the same predictions with two paragraph projections.

| Archive | Completed | Answer F1 | Passage evidence F1 | Quote evidence F1 |
| --- | ---: | ---: | ---: | ---: |
| control-43-6 | 19/19 | 49.915 | 38.743 | 46.455 |
| witness-43-6 | 18/19 | 46.880 | 34.357 | 40.607 |
| control-250-2 | 8/8 | 40.457 | 32.738 | 44.345 |
| directed-250-2 | 8/8 | 33.043 | 38.988 | 42.262 |

The eight-question ordering reverses. These deltas measure the evaluator. They give no evidence of improved generated answers. Quote intersection establishes location only. It cannot verify that every claim follows from a quote.

Reproduce with `agentic_score 250 2 --split test --spans --against data/benchmarks/028-eval/route-control-250-2.jsonl data/benchmarks/028-eval/route-directed-250-2.jsonl`. Omit `--spans` to use the original exported evidence.
