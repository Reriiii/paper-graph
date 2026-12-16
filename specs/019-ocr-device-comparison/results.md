# PP-OCRv4 CPU and CUDA comparison

**Keep ONNX Runtime on CPU for the current isolated worker.** CPU won all
12 paired tests. CUDA took 6.35 times as long overall. Text, region boxes
and complete ordered page blocks matched in every comparison.

## Matched Kaggle run

The [private comparison](https://www.kaggle.com/code/trnkinquc/paper-graph-ocr-cpu-vs-cuda)
ran on 2026-12-16. The host reported four CPUs and two Tesla T4s with
15,360 MiB each. Only GPU 0 was visible to the probe. Both arms used
the same Rust executable, two ORT intra-op threads, the same ORT 1.27.0
GPU distribution and identical PP-OCRv4 files. CUDA 13 and cuDNN 9 were
available. The CUDA 12 library lacked libnvrtc.so.12 and was skipped.
CUDA used heuristic convolution selection and disabled TF32.

Each measurement started a fresh worker. The first pass ran CPU first and
the second ran CUDA first. Times below include process launch, PDF decoding,
session creation, detection, recognition, output serialization and exit.
Compilation, downloads, a GPU preflight and output comparison are excluded.

| Window | CPU pass 1 | CUDA pass 1 | CPU pass 2 | CUDA pass 2 | Regions per pass |
|---|---:|---:|---:|---:|---:|
| Survey 1–2 | 3.493 s | 24.702 s | 3.279 s | 24.063 s | 39 |
| Cats vs. Dogs 1–2 | 2.221 s | 15.355 s | 2.233 s | 15.174 s | 22 |
| 0e94b419 1–2 | 0.991 s | 5.564 s | 0.896 s | 5.661 s | 7 |
| Survey 1–4 | 5.714 s | 37.441 s | 5.779 s | 37.263 s | 58 |
| Cats vs. Dogs 1–4 | 4.387 s | 24.174 s | 4.249 s | 24.153 s | 38 |
| 0e94b419 1–4 | 1.433 s | 7.966 s | 1.443 s | 7.877 s | 9 |
| Total | 18.239 s | 115.202 s | 17.879 s | 114.191 s | 173 |

The windows overlap. There are 12 distinct pages and 105 OCR regions in
the three four-page windows. The totals cover repeated measurements.

| Mean time | CPU | CUDA |
|---|---:|---:|
| Two-page worker, six starts each | 2.186 s | 15.087 s |
| Four-page worker, six starts each | 3.834 s | 23.146 s |
| Model setup per worker | 0.300 s | 0.662 s |
| First OCR image per worker | 1.075 s | 10.482 s |
| Subsequent OCR image, 18 calls per device | 1.038 s | 5.108 s |

The first image includes lazy initialization. Later images reuse both
sessions, although image dimensions vary. The engine processes one region
at a time. No true recognition batching was tested. Some pages did not invoke
OCR. The 30 image calls per arm accounted for 31.58 s of 36.12 s CPU wall time
and 217.73 s of 229.39 s CUDA wall time. Session creation alone cannot explain
the difference.

## Device and output checks

All 12 CUDA workers placed 328 detector nodes and 265 recognizer nodes on
CUDA. Eight recognizer operations (Slice, Concat and Gather) remained on CPU.
The CPU workers placed both graphs wholly on CPU. Both arms used verbose
placement logs. GPU utilization sampled every 250 ms peaked at 8%, with
309 MiB peak observed memory use. Sampling can miss brief kernel activity.
The profile suggests that serial, variable-size recognition work underuses
the GPU. The experiment did not isolate transfer, kernel or shape setup time.

The six CPU page hashes matched [the earlier app run](../018-ocr-throughput/results.md).
All paired hashes and page block comparisons matched as well. The test measures
preservation of evidence on this sample, not transcription accuracy against
ground truth. The default app provider and the earlier evaluation are unchanged.
Revisit CUDA after testing a persistent engine with batched recognition crops.

## Verification

The [instructions](quickstart.md) describe the probe. Raw reports, placement
logs, device samples and input hashes are local in
`data/benchmarks/kaggle-suite/device/gpu-v1/`. The executable SHA-256 was
`07abb52aebc78c8395469da732cea743a47b341d7515e36aad45ab288ec35975`.
Formatting, workspace Clippy and benchmark Clippy passed. The workspace
passed 482 tests with four ignored. The probe argument test passed separately.
A negative control requesting CUDA with a CPU-only runtime failed as expected.
