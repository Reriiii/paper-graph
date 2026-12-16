# MMLongBench-Doc OCR timings

See the [completed full benchmark](full-benchmark.md) for application timing,
coverage and answer diagnostics on 135 PDFs and 1,082 questions.

## Diagnosis

In the earlier four-CPU Kaggle audit, Rust compilation took 27 min 49 s.
Native extraction took 64.1 s for 135 PDFs. Extraction with OCR took
2,307.3 s. The slowest 30 documents accounted for 2,013.0 s (87.2%).
The audit used a 60 s soft limit for starting OCR pages within a PDF.
The production app instead started a separate process for every sparse
page. Each process reopened the PDF, loaded the models when an eligible
image was present and discarded Tract's input-shape plans on exit.
Production can process many more pages than this audit.

The earlier text-only run recorded 1,698.0 s across 982 timed questions.
Its 749 logged generation requests spent 1,144.4 s processing prompts
and 432.8 s generating tokens. These measurements come from separate runs.
They cannot be added to estimate the elapsed time of a multimodal run.

## Paired CPU experiment

The private [timing notebook](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-timing)
used four Kaggle CPUs and the first two pages of each of three slow PDFs.
It measured wall time including worker startup and JSON checks. The original
Tract binary was optimized. The first ONNX Runtime probe used unoptimized Rust
around the native library. Each row represents one pass in a fixed order.

| PDF prefix | Tract single pages | ORT single pages | ORT pairs | OCR regions by page |
|---|---:|---:|---:|---|
| asdaaburson | 24.556 s | 10.350 s | 10.549 s | 24, 15 |
| catvsdog | 16.660 s | 8.328 s | 7.660 s | 17, 5 |
| 0e94b419 | 7.024 s | 4.560 s | 3.920 s | 7, 0 |
| Total | 48.240 s | 23.238 s | 22.129 s | 68 |

SHA-256 hashes of the ordered page numbers and full blocks matched across
all three modes for every pair, including text, coordinates and page labels.
One page returned zero OCR regions in all modes. The paired worker used
54.1% less time than the original. Batching alone saved 4.8% against
ORT single pages and was slightly slower on the survey. This sample
cannot establish full-corpus accuracy or end-to-end speed.

## Application build

The [CPU build](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-build)
compiled the server in 10 min 56 s. It applied optimization level 2 to
pdf_oxide, extract, image, moxcms, zune-jpeg, flate2 and miniz_oxide, with
the rest of the dev profile at level 0. The earlier audit built the entire
server at level 2 with two build jobs. The new build used three jobs and a
different backend. Reusing the binary removes compilation from the GPU run.

| PDF prefix | App pages 1–2 | App pages 1–4 | First two pages match original |
|---|---:|---:|---|
| asdaaburson | 4.016 s | 6.588 s | yes |
| catvsdog | 2.707 s | 4.674 s | yes |
| 0e94b419 | 1.036 s | 1.778 s | yes |
| Total | 7.759 s | 13.040 s | all three pairs |

The six-page comparison gives a 6.22× extraction speedup (83.9% less
time) across separate CPU sessions. The app check timed the worker command
alone, while the earlier probe included a JSON check per invocation.
The extra six pages were smoke-tested only. The [CPU and CUDA comparison](../019-ocr-device-comparison/results.md)
and the [full application benchmark](full-benchmark.md) report the later runs.

Formatting and strict Clippy passed for the workspace, with a separate
strict Clippy run for the server with ocr-ort. The default workspace
passed 482 tests with four ignored. The extract and ingest suites passed
102 tests with ocr-ort enabled. The Windows worker also recovered the
same 24 and 15 regions on the survey pages.

Raw results are local under `data/benchmarks/kaggle-suite/` in
`coverage-v1/coverage.jsonl`, `mmlong-v2/`, `ocr-timing-v1/timings.jsonl`
and `ocr-build-v1/smoke.jsonl`. See the [setup guide](quickstart.md).
