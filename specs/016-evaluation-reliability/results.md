# Offline replay · 16 December 2026

The new exporter was tested on archived outputs and the completed Kaggle text run. No generation, embedding or model-based grading was requested for these checks. Local outputs are in `data/benchmarks/kaggle-suite/verified-v1/`.

## QASPER

The external v0.3 evaluator found zero missing questions in all three files.

| Cohort | Previous Answer F1 | Prepared Answer F1 | Evidence F1 |
|---|---:|---:|---:|
| Archived GPT-6 Luna, 1,451 | 29.46 | 36.62 | 48.04 |
| Groq GPT-OSS-120B, 20 | 23.44 | 37.50 | unavailable |
| Groq Qwen3.8-27B, 20 | 34.75 | 38.64 | unavailable |

These changes are entirely attributable to export policy. The 20 questions cover six papers and informed the policy, so they cannot establish a model ranking. Empty evidence lists on the provider replay are placeholders for the external scorer.

## Scholar-CS

All 106 archived Paper Graph links resolved on 15 cases. In the released OpenScholar comparison, 77 of 570 numeric citations exceeded the available contexts across 15 cases. Strict preparation rejected the batch without creating a file. Audit mode kept all 30 rows and removed stale judgments. The TURL marker now ends the TURL statement. The next TAPEX sentence has no inherited citation. The explicit TAPEX marker resolves to its own document. All 106 links in the separate Paper Graph application export also resolved. The previous comparison remains unsuitable for ranking citation support.

## MMLongBench-Doc

The completed Kaggle text run used Qwen2.5-7B and native extraction on revision 25e7c34. There were 129 answers, 853 abstentions and 100 missing rows. Of 859 answerable questions, 652 were refused. Of 223 unanswerable questions, 201 were refused and 14 received answers. On 844 answerable questions with positive page annotations, retrieval touched any annotated page 475 times and all pages 389 times. Citations touched any annotated page 87 times and all pages 64 times.

The strict first-line diagnostic counted 20 exact answers separately from 201 correct abstentions. The archived run had 22 exact answers and 111 correct abstentions. The strict check misses semantically equivalent text and complex lists. It cannot replace the benchmark's official extraction and similarity scoring. Do not rank the two systems by adding these counts.

## Verification

476 workspace tests passed, including offline evaluator regressions. Three pre-existing performance tests were ignored. Formatting and strict Clippy passed. Reusing an existing output path returned an error and its SHA-256 stayed unchanged.
