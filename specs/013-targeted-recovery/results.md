# Release 7 verification

## Offline grounding

With a two-passage budget, the first answer supports only the zircaloy part. The targeted search keeps its cited passage and retrieves the separate observation passage for the fallow subset. Verified new text is appended without rewriting the first answer. A refusal, an altered quote, or a quote from an old source restores the first answer and its original source previews. The same-topic distractor outside the selected source never enters either prompt. Each scenario makes exactly two scripted answer calls.

## Whole-PDF recovery acceptance

The diagnostic uses the full 27-page `watch_d.pdf` from MMLongBench-Doc with a two-passage budget and a custom compound question about firmware updates and adding favorite cards. No annotated pages were supplied to retrieval. Both versions use local Qwen2.5-7B and Qwen3-Embedding. The previous build answered the firmware part and stopped.

The updated build makes two model calls. The first answers the firmware part using passage 13 on original pages 11–12. The follow-up replaces the uncited passage with passage 37 from pages 26–27 and adds the Favorites menu path from page 27. The first-pass firmware sentence stays unchanged, and its citation keeps the same marker, passage ID, page range, and excerpt. The probe checks both final citations against the live passage store. The added quote establishes where to go on the watch. The app withheld the generated icon details because they did not match the extracted text.

The input, event trace, raw local model replies, and acceptance check are saved under `data/benchmarks/release-7/` as `watch-update-favorites-before.json`, `watch-favorites-acceptance.json`, `watch-favorites-acceptance.model.json`, and `watch-favorites-acceptance-check.json`.

## Matched local benchmark

The fixed cohort includes the seven Release 6 control questions and four original MMLongBench-Doc compound questions. Both arms use local Qwen2.5-7B and Qwen3-Embedding. The before build is Release 6. The after build adds targeted retry while retaining the existing question-splitting rules. Outputs are manually compared with the pinned references.

A first experimental after run also changed how the initial question was split. It changed question 1 from an abstention to the incorrect answer “No”. That parsing change was removed before the final comparison. The experimental artifacts remain available for diagnosis.

| Measure | Release 6 | Final Release 7 |
|---|---:|---:|
| Correct against reference by manual review, including the correct refusal | 3/11 | 3/11 |
| Retrieved every annotated page on eligible questions | 9/10 | 9/10 |
| Cited an annotated page on eligible questions | 4/10 | 4/10 |
| Abstentions | 7 | 7 |

All eleven cases kept the same retrieved pages. Two answers changed wording. Question 74 still gave both reference facts and an incomplete-evidence notice. Question 438 changed its citations and remained wrong. Each final run emitted one source preview batch, so the default-budget control did not exercise a second pass. The separate whole-PDF diagnostic exercised and passed that recovery check under its documented two-passage budget.

The final raw runs are under `data/benchmarks/release-7/before/` and `data/benchmarks/release-7/acceptance-control/`. `acceptance-control-comparison.json` records paired outputs and reference answers. No hosted inference or grading API was used.

Release 7 meets its acceptance checks. The targeted diagnostic confirms one correct supported addition. The control shows no observed accuracy regression on this fixed cohort, with no evidence of benchmark-wide accuracy gains.
