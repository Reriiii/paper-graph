# Release 7 verification

## Offline grounding

With a two-passage budget, the first answer supports only the zircaloy part. The targeted search keeps its cited passage and retrieves the separate observation passage for the fallow subset. A controlled retry answers both parts. If the retry answers only the second part or refuses, the first answer and its original source previews are restored. The same-topic distractor outside the selected source never enters either prompt. Each scenario makes exactly two scripted answer calls.

## Matched local benchmark

The fixed cohort includes the seven Release 6 control questions and four original MMLongBench-Doc compound questions. Both arms use local Qwen2.5-7B and Qwen3-Embedding. The before build is Release 6. The after build adds targeted retry while retaining the existing question-splitting rules. Outputs are manually compared with the pinned references.

A first experimental after run also changed how the initial question was split. It changed question 1 from an abstention to the incorrect answer “No”. That parsing change was removed before the final comparison. The experimental artifacts remain available for diagnosis.

| Measure | Release 6 | Final Release 7 |
|---|---:|---:|
| Correct against reference by manual review, including the correct refusal | 3/11 | 3/11 |
| Retrieved every annotated page on eligible questions | 9/10 | 9/10 |
| Cited an annotated page on eligible questions | 4/10 | 4/10 |
| Abstentions | 7 | 7 |

After reverting the parsing change, all eleven answer strings, retrieved pages, and cited pages matched the baseline. Every final run emitted one source preview batch. The local pilot did not produce a new second-pass answer. Question 74 contained both expected facts and still displayed the existing incomplete-evidence notice. The recovery fixture demonstrates the expected behavior under a controlled missing-evidence condition. A real-document recovery gain remains unverified.

The raw runs are under `data/benchmarks/release-7/before/` and `data/benchmarks/release-7/final/`. `final-comparison.json` records paired outputs and reference answers. No hosted inference or grading API was used.
