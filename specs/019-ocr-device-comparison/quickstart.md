# Reproducing the PP-OCRv4 device comparison

Build the Rust example with `cargo build --locked -p extract --features ocr-bench --example ocr_device`.
Use the same optimization settings on both devices. The private
[build notebook](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-device-build)
uses the dependency overrides from [018](../018-ocr-throughput/results.md).
Run `cargo test -p extract --features ocr-bench --example ocr_device` for
the offline argument checks.

The [comparison notebook](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-cpu-vs-cuda)
uses a single executable on one host with an official Microsoft ONNX Runtime
1.27.0 GPU library, both PP-OCRv4 weights and the English dictionary from
[018](../018-ocr-throughput/quickstart.md). The Rust binding registers CUDA
only when requested and fails on registration errors. Use an absolute path to
the trusted library, and ensure its CUDA and cuDNN dependencies resolve.

For a manual diagnostic on the same public benchmark inputs, run the worker
under a 60-second supervisor with `ORT_LOG=verbose` and two Rayon threads.

```text
ocr_device cpu  ORT_LIBRARY MODEL_DIRECTORY PDF LAST_PAGE
ocr_device cuda ORT_LIBRARY MODEL_DIRECTORY PDF LAST_PAGE
```

Use the first two and first four pages of each sample. The probe returns the
ordered page blocks on stdout. Keep extracted data out of Git. Inspect stderr
for two ONNX session placement reports, `ocr_setup_us` (model loading and
session initialization) and `ocr_image_us PAGE MICROSECONDS` (combined detection
and recognition, including the OCR engine's own preprocessing). Page decoding,
chart handling and worker startup contribute to wall time outside these spans.
Only compare matching successful windows. Check for GPU nodes in both sessions
and equal OCR output before interpreting the numbers.

The local Kaggle notebook directories are under `data/benchmarks/kaggle-suite/`.
Their names match the private kernel slugs. Neither the app's provider settings
nor the running evaluation are changed by the probe.
