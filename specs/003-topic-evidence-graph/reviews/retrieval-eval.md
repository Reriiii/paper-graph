# Graph-assisted retrieval evaluation

The pilot is disabled by default. Set `graph.assisted_chat = true` to opt in. Default activation requires both release criteria in the [feature spec](../spec.md#measurable-outcomes), including a manual citation-support review of representative model answers.

Run the paired offline evaluation with `cargo test -p notebook --test grounding -- --nocapture`. The [held-out harbor sensor fixture](../../../fixtures/grounding/topic-evidence-graph/cases.toml) contains 13 synthetic questions and exact evidence anchors. Both variants use the same question, scope, embedder, and maximum serialized source payload of 192 KiB. The test repeats at two passages and the configured default of ten passages. It scores stored passage identities against the fixture and checks each emitted citation against the current paper, passage, page label, and quote. It also checks the hidden-edge and empty-graph baseline fallback.

The stub can state only an annotated fact for which the selected context contains its annotated supporting passage. Its refusal and citation counts measure the app's offline behavior. A paired live-model run and manual assessment of factual accuracy and citation support are pending.

The offline suite passed all five tests. With two passages, both comparison questions recovered their second expected anchor. At the default ten-passage budget, both variants recovered every expected anchor and the pilot gained none. All three refusal cases refused in both variants. All emitted citations resolved to current, allowed passages, and the five direct factual cases retained the same scripted facts. SC-004 was unmet at the default budget. The manual portion of SC-005 remains pending.

Each pair below is baseline → pilot. Timings are from a local Windows debug run and include the time to retrieve or complete one scripted turn.

| Passages | Case | Anchors | Source bytes | Retrieval (ms) | Turn (ms) | Stub outcome | Citations |
| ---: | --- | --- | --- | --- | --- | --- | --- |
| 2 | origin-pulse | 1/1 → 1/1 | 496 → 496 | 1.94 → 2.38 | 2.51 → 2.29 | Answered | 1 → 1 |
| 2 | origin-sampling | 1/1 → 1/1 | 467 → 467 | 1.52 → 1.90 | 3.20 → 2.51 | Answered | 1 → 1 |
| 2 | origin-run-duration | 1/1 → 1/1 | 496 → 496 | 2.51 → 1.57 | 3.03 → 2.78 | Answered | 1 → 1 |
| 2 | follow-up-salinity | 1/1 → 1/1 | 427 → 427 | 2.22 → 1.49 | 2.55 → 2.41 | Answered | 1 → 1 |
| 2 | distractor-heat | 1/1 → 1/1 | 448 → 448 | 1.48 → 1.57 | 2.79 → 2.49 | Answered | 1 → 1 |
| 2 | direct-citation | 1/1 → 1/1 | 450 → 450 | 2.11 → 3.38 | 3.55 → 4.42 | Answered | 1 → 1 |
| 2 | compare-calibration | 1/2 → 2/2 | 496 → 461 | 1.65 → 4.71 | 3.09 → 5.86 | Answered | 1 → 2 |
| 2 | fixed-pair-comparison | 1/2 → 2/2 | 496 → 450 | 1.79 → 3.83 | 3.04 → 5.64 | Answered | 1 → 2 |
| 2 | follow-on-relationship | 1/1 → 1/1 | 450 → 450 | 1.70 → 4.37 | 2.56 → 6.14 | Answered | 1 → 1 |
| 2 | one-sided-shielding | 1/1 → 1/1 | 496 → 496 | 2.22 → 4.54 | 4.16 → 6.20 | Answered | 1 → 1 |
| 2 | fixed-scope-excludes-follow-up | 0/0 → 0/0 | 0 → 0 | 1.65 → 2.69 | 2.37 → 3.06 | NotFound | 0 → 0 |
| 2 | different-topic | 0/0 → 0/0 | 0 → 0 | 1.46 → 1.54 | 2.80 → 2.56 | NotFound | 0 → 0 |
| 2 | unanswerable | 0/0 → 0/0 | 0 → 0 | 1.68 → 1.51 | 1.93 → 1.87 | NotFound | 0 → 0 |
| 10 | origin-pulse | 1/1 → 1/1 | 1357 → 1357 | 1.23 → 1.07 | 1.96 → 2.97 | Answered | 1 → 1 |
| 10 | origin-sampling | 1/1 → 1/1 | 1357 → 1357 | 1.63 → 1.66 | 3.00 → 3.64 | Answered | 1 → 1 |
| 10 | origin-run-duration | 1/1 → 1/1 | 1357 → 1357 | 1.51 → 1.55 | 3.24 → 2.79 | Answered | 1 → 1 |
| 10 | follow-up-salinity | 1/1 → 1/1 | 1357 → 1357 | 2.12 → 2.36 | 2.76 → 2.41 | Answered | 1 → 1 |
| 10 | distractor-heat | 1/1 → 1/1 | 1357 → 1357 | 1.69 → 1.39 | 3.29 → 3.69 | Answered | 1 → 1 |
| 10 | direct-citation | 1/1 → 1/1 | 1139 → 1139 | 2.08 → 3.13 | 3.19 → 4.66 | Answered | 1 → 1 |
| 10 | compare-calibration | 2/2 → 2/2 | 1357 → 1357 | 1.76 → 4.40 | 3.05 → 6.17 | Answered | 2 → 2 |
| 10 | fixed-pair-comparison | 2/2 → 2/2 | 1139 → 1139 | 2.52 → 4.42 | 2.75 → 5.79 | Answered | 2 → 2 |
| 10 | follow-on-relationship | 1/1 → 1/1 | 1357 → 1357 | 1.82 → 4.48 | 2.91 → 5.91 | Answered | 1 → 1 |
| 10 | one-sided-shielding | 1/1 → 1/1 | 1139 → 1139 | 2.86 → 5.30 | 3.09 → 5.98 | Answered | 1 → 1 |
| 10 | fixed-scope-excludes-follow-up | 0/0 → 0/0 | 0 → 0 | 1.08 → 2.02 | 2.28 → 3.14 | NotFound | 0 → 0 |
| 10 | different-topic | 0/0 → 0/0 | 0 → 0 | 1.66 → 1.11 | 2.09 → 1.74 | NotFound | 0 → 0 |
| 10 | unanswerable | 0/0 → 0/0 | 0 → 0 | 1.07 → 1.00 | 2.26 → 2.01 | NotFound | 0 → 0 |
