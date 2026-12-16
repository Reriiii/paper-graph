# Release 9 verification

## Whole-document acceptance

The chat endpoint inferred page locations from the question or the indexed caption. The original PDFs were uploaded through the app. Benchmark answer keys and annotated pages were used for scoring and were absent from the requests and indexes.

| Check | Answer | Citation |
|---|---|---|
| MMLongBench-Doc 14, time spent with family and friends in 2010 | 21% | Original PDF page 14 |
| MMLongBench-Doc 63, color of the isolated line in Figure 5 | Red | Original PDF page 8 |
| RAPTOR Table 3, GPT-4 with RAPTOR F1 on QASPER | 55.7 | Original PDF page 8 |

All three citation previews returned HTTP 200. Each JPEG data URI matched the image produced for that page by the isolated worker. For the table acceptance check, the published row lists 53.1, 55.7, and 36.6 under GPT-3, GPT-4, and UnifiedQA 3B respectively. This separately written question is outside the scored cohorts.

## Development pilot

The seven MMLongBench-Doc IDs in [pilot-cohort.json](pilot-cohort.json) were pinned before either run. Release 8 and Release 9 used Qwen2.5-7B-Instruct Q4_K_M, Qwen3-Embedding-0.6B Q8_0, and Qwen3-VL-2B-Instruct Q4_K_M through loopback llama.cpp. The arms used the same original PDFs and model settings. The Release 8 preflight with a mismatched embedding alias was discarded, and all seven documents were reprocessed with the corrected alias for comparison.

| Case | Release 8 | Release 9 | Judgment |
|---|---|---|---|
| 14 | Abstained | 21%, page 14 | Recovered |
| 29 | Abstained | Abstained | Missed table arithmetic |
| 50 | Abstained | Abstained | Missed cartoon interpretation |
| 63 | Abstained | Red, page 8 | Recovered |
| 70 | Abstained | Abstained | Missed axis labels |
| 77 | Abstained | Abstained | Missed icon count |
| 131 | Abstained | Abstained | Correct abstention |

Correctness rose from **1/7 to 3/7**, including the correct abstention. The initial candidate counted an orange status dot as a red logo on case 131. The released count route requires a visual region in the question and checks the requested attributes. The replay preserved the abstention. Treat the seven cases as development results because that case informed the final routing.

## Additional benchmark cases

The four IDs in [additional-cohort.json](additional-cohort.json) were selected from questions absent from the earlier local predictions, then fixed before the release-build replay. Both releases scored **0/4**. Three questions share a scanned manual that needed local OCR for ingestion. Its printed page numbers are one behind the physical PDF pages.

| Case | Release 8 | Release 9 | Reference and evidence |
|---|---|---|---|
| 313 | Abstained | 1, physical PDF page 10 | 2, physical PDF page 11 |
| 315 | Abstained | Abstained | 2, physical PDF page 14 |
| 316 | Abstained | Abstained | 0, physical PDF page 14 |
| 963 | Abstained | Abstained | 5, physical PDF page 4 |

In a separate diagnostic, substituting physical PDF page 11 in question 313 returned **2** with a live citation. The scored run used the unmodified question and retains the miss. The released locator supports physical pages and recognized captions. Printed page numbers and exact counts without a named visual region remain gaps. The paired results establish a gain on the development pilot and leave accuracy on previously unused cases unproven.

## Release 8 safeguards

A reprocessed copy of the original 112-page PDF returned `https://w.wiki/6gb` from page 47. The existing embedded-image routes returned **Start new search** from the screenshot and **2** from the photograph. Those older citations still refer to the original image regions.

The chart replay returned **3 percentage points** from Oman at 60% and Egypt at 57%. All 11 fixed text control questions matched the Release 8 answers, outcomes, retrieved pages, and cited pages.

## Quality gates and run records

Formatting, strict workspace Clippy, all **463** workspace tests, and strict Clippy with SSR and OCR passed. The server-enabled Windows build passed. The runs used local models with zero paid inference calls.

Run records are under `data/benchmarks/release-9/`. `paired-comparison.json` preserves both predictions and verdicts for every scored case. The saved `preview-*.json` files record the image comparisons. `annotated-page-313.jsonl` preserves the page-number diagnostic, and `fixed-control/comparison.json` records the regression replay.
