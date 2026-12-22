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

### English word spacing

The pinned English recognizer emits 97 classes, including the CTC blank.
The upstream dictionary has 95 entries and already ends in a space. With
`pdf_oxide` 0.3.78 the last class is then skipped, joining words together.
Keep the original dictionary as a backup and append one additional line
containing a single ASCII space and LF to the working copy **once**.
The resulting 96-entry file has SHA-256
`aab362a7748f5e47d2440f67ecbcb7aab0f1a4d43dda470edb46570fbccf7f82`.
This adjustment is specific to the pinned model and dictionary above.

### Windows development server

Place the verified runtime DLLs and accompanying notices under `target/debug`
beside the server executable. Restore them after `cargo clean`. In the existing
`[ingest]` section, set `ocr_model_dir` to the full model directory and leave
`ocr_disabled` unset or false. Start the server from the repository root with
the OCR feature on each restart.

```powershell
$env:PATH = "$PWD\.codex\bin;$env:PATH"
cargo leptos watch --bin-features ssr,ocr-ort
```

Check **Chat settings → PDF text & OCR** for **Files installed**. Import an
image-only PDF in a test workspace, then search for two adjacent words in
keyword mode. Verify the page number and word spacing. Existing sources
retain their previous extraction until you explicitly reprocess them.

## Kaggle benchmark setup

The [reported run](full-benchmark.md) used private notebooks. To repeat the
setup, compile the Linux server on CPU with the command above. Transfer the
server, matching runtime library and a SHA-256 manifest to the GPU session.
Verify the hashes and check the OCR region count on a known scanned page
before loading Qwen. A successful PDF parse alone cannot validate OCR.

The GPU notebook keeps one ingestion job and a single generation slot.
It records setup time, per-document ingestion, observed stage changes,
per-question latency and outcomes. Polling every 500 ms can miss short stages.
The summary includes setup, indexing and query times separately. Documents
that never become ready have no timed questions. Check their outcomes and
the 1,082 unique indices before interpreting any latency or score.
