# Release 8 verification

## Whole-PDF visual verification

Both app instances ingested the original 27-page Avalaunch slide deck through the upload endpoint. The question was “How many children are being read to in the photograph of Page 3?” The text-only app abstained. With local Qwen3-VL-2B-Instruct enabled, two differently worded observations agreed and the app answered **2**, citing page **3**. The conversation API returned the same citation after the turn ended. The citation image route returned HTTP 200 and its data matched the image decoded from the original PDF byte for byte. Asking for page 999 produced an abstention. Requesting the image under a different paper ID returned HTTP 404.

## Chart arithmetic

The replay uses the chart series recovered from original page 11 of the Arab Youth Survey PDF in MMLongBench-Doc. The question asks for the percentage-point difference between Oman and Egypt for respondents for whom traditional values mean a lot. The app returned **3 percentage points**, using **60%** and **57%** from the same series. The page 11 citation resolves to both published operands. The answer made zero language-model calls. This diagnostic supplied the original OCR page during Release 6 extraction, so it measures evidence selection, arithmetic, and citation verification on that page.

## Fixed text retrieval control

Both runs use the fixed Release 7 cohort and the same loopback Qwen2.5-7B and Qwen3-Embedding models. Each run answered the same three questions correctly by manual comparison with the references. Retrieval changed for questions 6 and 438. Both cases kept their previous correctness judgments. The cohort establishes behavior on these 11 cases.

| Measure | Release 7 | Release 8 |
|---|---:|---:|
| Correct, including the correct refusal | 3/11 | 3/11 |
| Retrieved every annotated page on eligible cases | 9/10 | 9/10 |
| Cited an annotated page on eligible cases | 4/10 | 4/10 |
| Abstentions | 7 | 7 |

## Visual embedding pilot

Qwen3-VL-Embedding-2B ranked the expected image first for **4 of 4** questions against four preselected crops, including a photo, two similar survey charts, and an architecture figure. The smallest top-two cosine margin was **0.055** for the country chart. The trial measured selection among those crops. Full-document page retrieval and answer accuracy remain separate evaluation questions. The production app uses page-directed image selection and keeps the vector route experimental. [Qwen3-VL-Embedding-2B model card](https://huggingface.co/Qwen/Qwen3-VL-Embedding-2B)

## Quality gates

Formatting, strict workspace Clippy, all 453 workspace tests, and strict Clippy with the server and OCR features passed. The live test server was built on Windows using `CARGO_PROFILE_DEV_DEBUG=0`, which kept the generated Rust library within the linker’s size limit.

Artifacts are under `data/benchmarks/release-8/`. Visual answer streams are in `photo-vision.jsonl`, `photo-text.jsonl`, and `photo-missing-page.jsonl`. The saved preview and acceptance check are in `photo-region.html` and `photo-acceptance.json`. Chart evidence and generation traces are in `chart-events.json` and `chart-events.model.json`. The matched control is in `control/` and `control-comparison.json`. The pilot rankings are in `visual-embedding-pilot.json`. All model calls used loopback servers.
