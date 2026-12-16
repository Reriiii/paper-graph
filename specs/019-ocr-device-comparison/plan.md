# Plan

Reuse the Rust extraction worker with a benchmark-only example and the existing
locked ort binding. Select the execution provider before constructing the two
sessions, make CUDA registration errors fatal, and collect placement logs.
Time the original two-page windows and the app's four-page maximum. Pair the
same pages across devices and compare complete page blocks. Check first-image
and subsequent-image costs separately. Use a CPU notebook for compilation and
a separate private GPU notebook for inference only.

## Constitution checks before and after design

I and V. Rust-only probe with existing ONNX Runtime bindings. II. Compare all
evidence without producing answers. III. Keep byte, pixel, page and text bounds.
Use isolated workers under a deadline and fixed public inputs. IV. Test invalid
device selection and limits offline and check real outputs on Kaggle.

## Complexity tracking

| Capability | Dependency | Decision |
|---|---|---|
| CUDA registration | ort 2.0.0-rc.13 (MIT/Apache-2.0), ort-sys, Microsoft ONNX Runtime 1.27.0 (MIT) | The existing pdf_oxide binding is already vetted in 018. Enable the optional CUDA API directly in the probe. No new lockfile packages. The pure Rust Tract backend has no CUDA provider for these checkpoints. Use a verified Linux runtime archive with CUDA and cuDNN supplied on Kaggle. No new native dependency in the standard app. |
