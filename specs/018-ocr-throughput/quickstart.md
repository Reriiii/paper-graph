# Running the faster OCR worker

Use `cargo build --locked -p paper-graph --features ocr-ort --bin paper-graph`
for the optional ONNX Runtime backend. The existing `ocr` feature selects Tract.
Build with one backend at a time. Standard builds without OCR are unchanged.

Use the official [ONNX Runtime 1.27.0 release](https://github.com/microsoft/onnxruntime/releases/tag/v1.27.0).
Verify the archive before installing the library next to the executable in a
trusted directory. The isolated PDF worker clears its environment, including
`ORT_DYLIB_PATH`. Repeat the installation beside a separate diagnostic executable
if using one. Keep the runtime license and third-party notices with the binary.

| Archive | SHA-256 | Library name beside executable |
|---|---|---|
| onnxruntime-linux-x64-1.27.0.tgz | `547e40a48f1fe73e3f812d7c88a948612c23f896b91e4e2ee1e232d7b468246f` | libonnxruntime.so |
| onnxruntime-win-x64-1.27.0.zip | `c5c81710938e68079ff1a192b04897faabe4b43830d48f39f27ecd4e16138bfc` | onnxruntime.dll |

Set `ingest.ocr_model_dir` to the absolute directory containing the
[detector and English recognizer](https://huggingface.co/xberg-io/paddleocr-onnx-models/tree/e1f72a27a851a52ee36c8ea51a461485a8650c89)
and [en_dict.txt](https://github.com/PaddlePaddle/PaddleOCR/blob/2172c14bf65ceacf37a839ebbe61117a6339a865/ppocr/utils/en_dict.txt).
The expected filenames are `ch_PP-OCRv4_det_infer.onnx`,
`en_PP-OCRv4_rec_infer.onnx` and `en_dict.txt`.

## Kaggle

The private [CPU build](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-build)
applies the Rust changes to the existing private source snapshot, compiles the
app, checks six windows, and exports the binary, library and SHA-256 manifest.
Refresh the build when the app revision changes. Its source patch is specific
to the input snapshot. Use a fresh source archive and drop that patch for a
newer revision that already contains these changes.

The updated GPU notebook is in
`data/benchmarks/kaggle-suite/paper-graph-multimodal-evaluation/`.
It consumes the CPU build as a kernel input, verifies the manifest and checks
for positive OCR region counts on each of the first two survey pages before
fetching Qwen weights. A successful PDF parse alone cannot validate OCR.
The original notebook is archived in `ocr-perf/v2/` in the same suite.
These local benchmark directories are outside Git.

The GPU notebook keeps one ingestion job and a single generation slot.
It records setup time, per-document ingestion, observed stage changes,
per-question latency and outcomes. Polling every 500 ms can miss short stages.
The summary includes setup, indexing and query times separately. Documents
that never become ready have no timed questions. Check their outcomes and
the 1,082 unique indices before interpreting any latency or score.
