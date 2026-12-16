# Validation replay and PDF coverage

## Fixed first-pass replies

The same 20 QASPER questions across six papers were replayed for four providers. Each arm used identical stored prompts, replies, ordered passages and model settings before and after the validator change. Only validation ran. No retrieval, generation or judge requests were made. The cases informed the implementation, so these results are development diagnostics.

| Configuration | Answered before | Answered after | Answer F1 before | Answer F1 after |
|---|---:|---:|---:|---:|
| Kaggle Qwen2.5-7B | 11 | 12 | 15.77 | 19.37 |
| Kaggle Qwen3.8-27B | 17 | 17 | 13.98 | 13.98 |
| Groq GPT-OSS-120B | 3 | 6 | 8.01 | 17.06 |
| Groq Qwen3.8-27B | 17 | 17 | 17.00 | 17.00 |

All 48 previously accepted outputs were unchanged. Four new answers covered three different questions. The two numerical recoveries returned the full source sentence reporting 3,857 speech segments. The other two recovered the named representation learning objectives and the POS-tag evaluation method. The source excerpts were reviewed for these four changes. A draft also let through a source list that was absent from the cited passage and a general summary with rejected supporting quotes. The final checks withheld both.

The official QASPER scorer evaluated the complete validated answer after the v1 application export. All IDs matched. This differs from the earlier raw provider replay which scored the first direct line before validation. The current study measures only the validation stage, with no conversation history, graph comparisons, multi-part recovery or retriever retries. It provides no estimate of full MMLongBench-Doc performance.

Local artifacts are under `data/benchmarks/kaggle-suite/`. See `quantity-before.log`, `quantity-after.log`, and `quantity-replay/` for per-arm scoring copies, changes and the summary.

## Kaggle extraction audit

The paired CPU job ran the prior revision 25e7c34 on 135 PDFs. Native extraction and OCR each produced usable output on the same 126 documents, covering 982 of 1,082 questions. The eight encrypted files accounted for 93 missing cases and one scanned manual for seven. Total recorded extraction time was 64.1 seconds native and 2,307.3 seconds with OCR. The audit measured document success, not whether text or visual evidence was available on each reference page. These timings support testing selective page processing before increasing full-document OCR work. The per-document records are in `coverage-v1/coverage.jsonl`.

## Full scientific QA baseline

The Kaggle Qwen2.5-7B run finished on the earlier 25e7c34 code. The official v0.3 scorer reported 25.72 Answer F1 on its original export and 27.81 after v1 preparation. Both had 33.59 Evidence F1 and zero missing questions. Of the 712 refusals, 547 were among the 1,208 unanimously answerable questions, 95 among the 164 disputed questions, and 70 among the 79 unanimously unanswerable questions. Nine unanimously unanswerable questions received answers. These are pre-change measurements.

The corresponding Scholar-CS pilot answered 9 of 15 questions. Its 65 citation occurrences resolved to supplied contexts. This checks reference integrity only. The ungraded outputs and prepared copies are in `qa-v2/` and `verified-v1/` in the local benchmark suite.

## Checks

Formatting and strict workspace Clippy passed. The default test run passed 480 tests. Three pre-existing performance checks and the local-data replay were ignored by default. The replay passed separately. The scoped chat fixture confirmed a single stub generation call and a live citation to the matching source page. Reusing the same number for the wrong survey produced a refusal without a leaked answer.

## Limits

The numerical fallback requires a short, single-line Answer response, one current marker, and a unique complete sentence matching the quantity and relevant terms. It handles unsigned decimal values with optional grouping and percentages. It does not infer values from visuals or equations. The word-overlap safeguard for repaired prose is a conservative filter and cannot prove semantic support. Printed page offsets, scanned manual extraction and broader visual answering remain separate work.
