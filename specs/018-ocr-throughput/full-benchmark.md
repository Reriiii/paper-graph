# Full MMLongBench-Doc rerun with optimized OCR

The private Kaggle notebook completed on 16 December 2026. It emitted all
1,082 unique question IDs across 135 PDFs. The app used the optimized Linux
build from this release, PP-OCRv4 through ONNX Runtime on CPU, and local
Qwen2.5-7B for answers, Qwen3-Embedding-0.6B for embeddings, and Qwen3-VL-2B
for selected visual checks. The three Qwen processes shared one Tesla T4.
The notebook verified its app and runtime hashes and recovered the expected
24 and 15 OCR regions in the survey preflight. The notebook and its raw
outputs are private. This report records the configuration and aggregate results.

## Wall time

| Phase | Time | Share of run |
|---|---:|---:|
| Setup | 3 min 52 s | 3.2% |
| PDF upload and indexing | 54 min 23 s | 45.2% |
| Answer requests | 61 min 36 s | 51.2% |
| Other benchmark overhead | 22 s | 0.3% |
| Total | 2 h 00 min 13 s | 100% |

About 41 min 30 s of indexing elapsed between observations attributed to
extraction, including 7 min 30 s waiting on one PDF that exceeded the notebook's
readiness deadline. Stage changes were observed by polling, so these figures
approximate time attributed to each stage. The visual server logged 68
completed inferences totaling 64.3 s of model processing. This excludes image
rendering and other request overhead.

The earlier native-text Kaggle run took about 48 min in total. On the 973
questions both runs answered or explicitly refused, median query latency
grew from 1.91 s to 3.51 s and p90 from 2.98 s to 5.53 s. This is a comparison
of configurations. They differ in app revision, ingestion workflow, GPU
placement, OCR and vision. The older multimodal run was canceled and provides
no paired full-run timing for the OCR change. The 6.22× improvement reported
in the [worker comparison](results.md) remains a six-page extraction measure.

## Coverage and answer diagnostics

| Metric | Native-text baseline | Optimized OCR and vision |
|---|---:|---:|
| Questions with a completed answer stream | 982 | 980 |
| Answers | 129 | 191 |
| Explicit abstentions | 853 | 789 |
| False abstentions on 859 answerable questions | 652 | 592 |
| Correct abstentions on 223 unanswerable questions | 201 | 197 |
| Attempts on unanswerable questions | 14 | 17 |
| At least one annotated page retrieved, out of 844 | 475 (56.3%) | 643 (76.2%) |
| At least one annotated page cited, out of 844 | 87 (10.3%) | 134 (15.9%) |
| Strict first-line exact answers, excluding abstentions | 20 | 21 |

On the 973 shared questions, answers increased from 129 to 187, while exact
answers increased from 20 to 21. On the 745 shared answerable questions with
page annotations, retrieval hits increased from 475 to 643 and citation hits
from 87 to 134. The rerun abstained on 484 shared questions where it retrieved
an annotated page, including 127 where the baseline had missed every annotated
page. The answer may still be absent from the retrieved passage even when the
page matches. The first-line metric can also miss equivalent wording and
longer answers. The follow-up offline scores below use a separate scoring step. The table
uses all 844 eligible questions for page hits, including those whose PDFs failed.

Of the 135 PDFs, 126 became ready, eight failed and one was still processing at
the readiness deadline. The eight failed PDFs match the encrypted files from
the earlier extraction audit and account for 93 questions. The notebook skipped
nine questions on the timed-out `digitalmeasurementframework22feb2011v6novideo-110221233835-phpapp01_95.pdf`.
The offline exporter classified these 102 questions as failures.

## Follow-up scoring and error analysis

Both runs used the 1,082 rows in the [upstream snapshot](https://github.com/mayubo2333/MMLongBench-Doc/tree/d73f0dc0be7e0a2ff6a403d5fe65fcd96461f384)
and its `eval/eval_score.py` functions. Paper Graph extracted the first answer
line locally in place of the default GPT-4o extraction stage. Explicit refusals
were mapped to `Not answerable`. Infrastructure failures received zero and
counted in the F1 precision denominator. These are diagnostic scores. A direct
leaderboard comparison requires matching the extraction protocol as well.

| Metric | Native text | Optimized OCR and vision |
|---|---:|---:|
| Overall Accuracy | 21.25% | 21.40% |
| Overall F1 | 5.32% | 6.00% |
| Answerable Accuracy | 3.37% | 4.02% |
| Unanswerable Accuracy | 90.13% | 88.34% |
| Single-page Accuracy | 5.85% | 7.40% |
| Cross-page Accuracy | 1.61% | 1.08% |

Of the 859 answerable questions, the optimized run attempted 174, declined
592 and lost 93 to document processing failures. For 401 of the refusals,
retrieved page ranges covered every annotated page. This measure does not
establish that the relevant passage or visual relationship reached the model.
The saved events also cannot distinguish a model refusal from a rejected draft.

All 43 attempted integer answers and 37 attempted list answers scored zero.
The extractor left units attached to some numbers and dropped later parts of
multi-part answers. For example, it retained only the first of two requested
items for question 74 (zero-based). An audit of full responses is needed to
separate grading losses from answer errors.

## Artifacts

The local directory `data/benchmarks/kaggle-suite/paper-graph-mmlong-ocr-optimized/outputs-v1/`
contains raw predictions, event traces, stage logs, `timing-summary.json`,
`summary.json`, `page-diagnostics.json`, `paired-page-summary.json` and the
prepared evaluation copy.
The page diagnostics use numeric intervals expanded from the application's
displayed page ranges. The prediction file SHA-256 was
`5c47d5532275da17f4872ee0612cc33187531a9d30e05d26cdd1ecd120ef8c72`.
The [baseline report](../016-evaluation-reliability/results.md) contains the
native-text diagnostic counts.
