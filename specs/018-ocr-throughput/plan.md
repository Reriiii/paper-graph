# Plan

The completed Kaggle coverage audit used 1,669 seconds for compilation and
2,307 seconds for OCR-enabled extraction across 135 PDFs. The application
creates one child per sparse page. Each new Tract process loses its cached
shape-specific plans. Compare the same public PDF pages, weights, detector
dimensions and dictionary with the existing pdf_oxide alternate backend.

## Constitution checks before research and after design

I and V. Keep the Rust implementation and isolate the optional native exception
below. II. Preserve page and region evidence without changing prompts or scoring.
III. Retain cleared child environments, limits and timeouts. IV. Test without
network or credentials and measure separately on public scans.

## Complexity tracking

| Capability | Dependency | License and maintenance | Justification |
|---|---|---|---|
| Optional OCR inference | pdf_oxide 0.3.78 feature ocr, ort and ort-sys 2.0.0-rc.13, Microsoft ONNX Runtime 1.27.0 | MIT/Apache-2.0 Rust binding, MIT runtime. Active pykeio project, Rust 1.88 minimum. | Native CPU kernels avoid the pure Rust backend's repeated graph specialization in isolated workers. Keep Tract for portable builds. Use the pinned binding required by pdf_oxide, dynamic loading and a checksum-verified library beside the executable. Only trusted fixed model files are loaded. No project unsafe code. |

The [ort binding](https://docs.rs/ort/2.0.0-rc.13/ort/) is pinned by
[pdf_oxide](https://docs.rs/crate/pdf_oxide/0.3.78/features). This feature adds
12 lockfile packages including the optional backend's ureq dependency and
its aws-lc-sys native TLS provider. The app passes local model paths and
does not use the library's model downloader. The default build does not
activate these extra packages.

## Implementation

The Leptos server build enables `ocr-ort` by default. Workspaces activate OCR
by configuring the local model directory. Direct Cargo builds can select
either supported backend explicitly.

Add a separate ocr-ort feature, keep ocr selecting Tract and limit native
threads. Amortize child startup with bounded consecutive sparse windows and
retain checkpoints and a single-page fallback. Check OCR output before using
the faster configuration in the notebook. Avoid rerunning full QA to time OCR.
