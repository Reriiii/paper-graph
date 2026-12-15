# Releases 1–5 closeout

The feature implementations and evaluation results have separate completion criteria. The artifacts below cover targeted verification. They do not establish benchmark-wide gains.

| Release | Verified | Still open |
|---|---|---|
| 1. Adaptive retrieval and evaluation | Replayed all 1,451 saved QASPER outputs with the archived scorer. Answer F1 was 29.46 with the original export and 36.06 with normalized answers. Evidence F1 stayed 48.04. The archived matched local hybrid run covers 20 questions. An offline Scholar-CS audit found numeric markers in 14 of 15 Paper Graph responses and 15 of 15 released OpenScholar responses. | Full new-generation QASPER run and Scholar-CS attribution regrade. Marker counts measure citation presence. The previous support grader used a hosted judge. |
| 2. Document understanding | Confirmed three native scan failures in the seven-question MMLongBench-Doc rerun. Reprocessed an exported survey page through production OCR and indexed one recovered passage. | Full-document coverage on the original scan and the broader benchmark. |
| 3. Grounded answers | Numeric and citation regression suites ran with the workspace tests. Native local QA produced four predictions and scored 0 of 7 on the fixed closeout questions. Hybrid chat cited the recovered survey excerpt. It returned Jordan with flattened OCR and Tunisia with OCR regions, while the reference is Oman. | Recover and validate chart and table label-to-value relationships before claiming answer-quality gains. |
| 4. Interactive graph | Re-ran workspace graph fixtures. The saved browser checks cover navigation and a supported comparison. | Live Topic 2 still has no verified labelled cross-paper comparison. No new live browser run or full QA re-evaluation was performed. |
| 5. Resumable extraction and visual evidence | Ingestion checkpoints sparse OCR pages, automatically requeues after progress, and reclaims interrupted jobs with checkpoints at startup. Offline regression verifies original page numbers and duplicate-free keyword indexing. The native watch manual probe retrieved pages 9–10 at rank 1. The excerpt probe confirmed OCR material is accessible to hybrid chat. | End-to-end retry and citation check on the complete 45-page survey. Automatic chart interpretation and full visual-region retrieval remain open. |

The survey excerpt is page 11 of the original PDF. In the exported single-page PDF it is page 1. The manifest preserves that relationship. We used the original question without adding reference answers. Both OCR runs indexed one passage and had no keyword hit for the exact question. The second run preserved 45 bounding boxes in the original embedded image's pixel coordinates. Hybrid retrieval using local Qwen embeddings found the passage in both runs. Local Qwen generated an incorrect answer each time. We made zero hosted model or judge calls.

## Saved artifacts

- `data/benchmarks/release-closeout/qasper-original-replay.json` and `qasper-normalized-replay.json` contain offline scorer outputs.
- `data/benchmarks/release-closeout/scholar-marker-coverage.json` contains the structural audit of the matched Scholar-CS inputs.
- `data/benchmarks/release-closeout/native-qa/` contains the seven-question run, including a report whose denominator retains the three native extraction failures.
- `data/benchmarks/release-closeout/ingestion-watch/retrieval.json` contains the normal ingestion and keyword retrieval probe.
- `data/benchmarks/release-closeout/survey-page-11-visual.json` maps the excerpt to the original page and gives embedded image coordinates.
- `data/benchmarks/release-closeout/survey-excerpt-ocr/` and `survey-excerpt-regions/` contain the indexes, extractions, keyword diagnostics, and local chat events for the scan.
