# Release 8 visual closeout

The local verifier now reads colors and visible labels in addition to counting objects. It uses the original embedded image from the requested PDF page. A supported answer returns a live citation that reopens exactly that image. An uncertain reading, a missing target, or a disagreement between readings yields an abstention.

## Whole-PDF results

| Case | Earlier behavior | Updated behavior |
|---|---|---|
| Avalaunch photo on page 3 | Correct count | Correct count of **2** |
| Color of Kailali in the map on page 12 | Abstained | **Yellow**, correct |
| Color of Beijing in the same map | Abstained | Correct abstention |
| Bike color in the picture on page 2 | Unanswerable reference | Correct abstention |
| Orange box in the College Board screenshot | Abstained | **Start new search**, correct |
| Green box in the same screenshot | Abstained | Correct abstention |
| Web address in a vector graphic | Abstained | Abstained |

The three successful visual citations returned HTTP 200. Each preview matched the bytes decoded from the original PDF. For the College Board screenshot, the question asks for PDF page 17 and the source image on that page visibly reads “Start new search.” The benchmark lists page 18, so the answer gets correctness credit while the original page 17 citation does not count as an annotated-page hit.

## Matched cohort

Of the 60 previously evaluated questions, three matched the expanded visual routing. The three original PDFs were indexed and queried through the app with loopback Qwen3-VL-2B enabled. The other 57 predictions are carried forward from the prior text replay because their questions do not match the new route. Correct answers increased from **10/60 to 11/60** in this targeted replay. The seven unanswerable cases remained correct. This is a gain on a pre-existing benchmark cohort. It does not estimate performance on the full benchmark.

## Independent verification

Four new questions were written from three additional original PDFs after the code was finalized and before either build ran them. The earlier build correctly abstained on the one unanswerable question and missed all three answerable questions. The final build answered the logo, diagram, and table header colors correctly and preserved the abstention. Each of the three answered citations reopened the exact inspected image. The independent check improved from **1/4 to 4/4**.

Formatting, strict workspace Clippy, all 459 workspace tests, and strict Clippy with SSR and OCR enabled passed. The original count and arithmetic checks still pass. Release 8 meets its scoped verification and readiness checks.

The verifier requires a dominant embedded image. A vector-only page can use the existing text path. Unrestricted chart parsing, multi-image figures, and the remaining evidence-to-answer failures still limit general benchmark scores.

The run records are under `data/benchmarks/release-8-visual-closeout/`. The paired comparison is in `paired-heldout-visual.json`. The exact-image checks and chat streams are saved as `citation-checks.json` and `ask-*.jsonl`. The new questions and verdicts are in `independent-cases.json` and `independent-comparison.json`. All inference ran on loopback servers.

## Page-local URL follow-up

MMLongBench-Doc question 28 asks for the address in the orange box on page 47. The earlier answer abstained. The PDF draws the box as a filled rectangle and stores the URL as selectable text. Text retrieval had grouped the URL with nearby Wiki links across many pages, and the page had no embedded image for the image verifier to inspect.

In both a fresh upload of the full 112-page PDF and a reprocessed copy of the previously indexed PDF, the app returned `https://w.wiki/6gb` with a citation to physical page 47. The citation served an `application/pdf` preview with the URL as the highlight target. Extraction validates containment against the filled rectangle, and the answer path uses the unique color match from the selected paper and page. The URL answer uses zero generation calls. The layout check requires selectable URL text in a single span and a supported filled rectangle. Multiple matching URLs yield an abstention.

Replacing only question 28 in the existing comparison raises the targeted score from **11/60 to 12/60**. The other 59 outcomes are carried forward. This update is a replay of a known failure. All 11 fixed-control answers, outcomes, retrieved pages, and cited pages matched the prior run. The full-PDF screenshot still returned **Start new search** and the photo count returned **2**. The chart query returned **3 percentage points** from Oman at 60% and Egypt at 57%.

Formatting, strict workspace Clippy, all 461 workspace tests, and strict Clippy with SSR and OCR enabled passed. The tests and benchmark runs used local resources. Release 8 meets its acceptance checks with the page-local URL fix.

Records are under `data/benchmarks/release-8-boxed-url/`, including `paired-boxed-url.json`, `ask-28.jsonl`, `final-reprocess.jsonl`, `url-citation.json`, `fixed-control/comparison.json`, and `chart/events.json`.
