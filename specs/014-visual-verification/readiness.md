# Release 8 readiness follow-up

The subsequent [visual closeout](closeout.md) records the final benchmark gain and independent image checks. This report preserves the earlier text-only follow-up.

## What the annotated-page replay showed

The earlier Release 8 build used the recovered text from the original annotated pages for eight development misses. It still abstained on the survey label, bibliography count, demographic chart, dataset claims comparison, and compound COVID-19 question. It cited the watch procedure while omitting the count. It identified the SnapNTell input as the variable `I` even when supplied page 6, where the answer is visible in the image. The survey alternatives replay gave the correct alternative after an unrelated “No.” The replay used the existing PDF extraction and the same local Qwen2.5-7B model.

The evidence failures differ by question. The survey label and watch procedure are present in the indexed text. The architecture example requires reading the figure. Other cases contain fragmented chart labels or values, so page retrieval alone cannot establish the answer. The benchmark's page-coverage metrics operate on passage page ranges, which can include intermediate pages that supplied no text.

## Verified fixes

- The whole 27-page watch manual now answers **2 steps**, citing the numbered instructions on original pages 9–10. No answer model call was made in the probe.
- The whole Pew survey uploaded through the app now answers **Less well off** from the chart caption and the adjacent **5%** label. The saved quotation includes both. No answer model was needed for the lookup.
- A cited numerical sentence passes validation when its complete text matches the cited source even if the model omits the quotation marker. The offline checks reject a changed number, a bare number fragment, and an unknown source marker.
- Formatting instructions and option lists stay with their question. Explicit follow-up questions continue to receive separate retrieval.

## Regression checks

- The original 27-page slide deck still returns **2** from page 3 through the local visual path. The citation preview returned HTTP 200 and matched the original image worker output byte for byte.
- The chart arithmetic replay still returns **3 percentage points**, with **60%** and **57%** from the same series and a live citation to original page 11.
- The compound watch replay still provides both the firmware update location and the Favorites menu path. It preserves the two live citations to pages 11–12 and 26–27.
- Formatting, strict workspace Clippy, all 458 workspace tests, and strict Clippy with SSR and OCR enabled passed.

## Fixed comparison

The revised build replayed the same 11 questions against a copy of the Release 8 index, using local Qwen2.5-7B and Qwen3-Embedding. The new correct answers were the Pew chart label and watch step count. The three previously correct answers stayed correct.

| Measure | Release 8 | Readiness update |
|---|---:|---:|
| Correct by manual comparison, including correct refusals | 3/11 | 5/11 |
| Retrieved all annotated pages on eligible questions | 9/10 | 9/10 |
| Cited an annotated page on eligible questions | 4/10 | 6/10 |
| Abstentions | 7 | 5 |

## Held-out comparison

The 60 questions come from the existing Release 4.5 holdout. The updated run replays the baseline index, keeping PDF extraction, vectors, and question scopes fixed. Both arms used the same Qwen model checkpoints. Three baseline generations that returned transport errors were repeated on fresh per-question indexes with the same extractor and model. All 60 questions have a final prediction in each arm. Correctness is a manual judgment against the supplied reference, including complete lists, exact numeric results, and correct abstentions. These figures differ from the official benchmark's full-suite scores.

| Measure | Release 8 | Readiness update |
|---|---:|---:|
| Correct, including correct abstentions | 10/60 | 10/60 |
| Correct on answerable questions | 3/53 | 3/53 |
| Correct abstentions | 7/7 | 7/7 |
| Retrieved at least one annotated page | 26/53 | 26/53 |
| Retrieved all annotated pages | 20/53 | 19/53 |
| Cited an annotated page | 8/53 | 8/53 |

The same ten questions were correct in both runs. Question 516 lost full page coverage and still answered correctly with an annotated-page citation. In the full replay, question 342 emitted a bare “Missing” marker inside the answer. A final formatting fix suppresses that marker in the offline regression. The isolated live replay of 342 still answered incorrectly, so this follow-up did not change the accuracy judgment. The improvements from the fixed development comparison did not transfer to this holdout, so the Release 9 accuracy gate remains open. Broad improvement needs evidence recovery for figures, charts, and tables on questions whose inputs still lack the answer, plus better answer formation where the full evidence is already present.

The raw results are saved under `data/benchmarks/release-8-readiness/`. The eight diagnostic runs are in the `oracle-*` directories. The targeted probes are saved as `watch-before.json`, `watch-after.json`, `reverse-chart.jsonl`, `photo-check.json`, and `chart-gap-regression.json`. The scored comparisons are in `control-comparison.json` and `holdout-comparison.json`. The isolated final replay is in `missing-marker-check/`. All inference used loopback servers.
