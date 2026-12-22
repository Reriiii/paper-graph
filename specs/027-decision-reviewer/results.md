# Experiment B • Decision 8B as a reviewer

**Keep this mode experimental.** It reduced Super calls, but did not improve answer
quality over the [archived controls](../026-evidence-recovery/paired-19.md).
The next experiment should test whether Decision can flag a need for more evidence
while an independent reader checks the exact entity before publication.

See the [follow-up routing study](routing-study.md) for the comparison with
Adaptive v2, synthetic API checks and [proposed design](../../docs/nvidia-qa-design.md).

## Protocol
On 2026-12-19 build `bc78332` ran the [text-only diagnostic](quickstart.md) on
QASPER offsets 43–48. All 19 IDs and question strings matched the archive.
Super generated drafts, planned tools and handled escalation. Embed and Rerank
were unchanged. The Decision reviewer scored validated complete proposals for
responsiveness, completeness, support and contradiction. It could approve,
request further investigation or defer to generative review. An abstention or
partial proposal went to Super. The app default remains unchanged.

The scorer reports best reference token and paragraph overlap on a 0–100 scale.
Missing rows receive zero. Historical controls used separate serving windows.
Variation in generated drafts, searches and throttling prevents causal attribution.

| Run | Saved | Answers | Declined | Errors | Answer F1 | Evidence F1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Adaptive v2 | 19 | 16 | 3 | 0 | 54.529 | 43.538 |
| Recovery first pass | 18 | 17 | 1 | 1 | 45.159 | 37.089 |
| Recovery with isolated retry | 19 | 17 | 2 | 0 | 50.422 | 42.352 |
| Decision first pass | 19 | 17 | 2 | 0 | 45.047 | 37.690 |

Recovery includes one partial response. Decision returned no partial responses.
On the **18 questions saved by both first passes**, Recovery scored 47.668 and
39.149 versus 41.995 and 34.228 for Decision. Answer F1 rose on five, fell on
three and tied on ten. Evidence F1 rose on two, fell on two and tied on fourteen.
One large swing drives much of the difference. Removing the parser question
post hoc would leave an Answer F1 gap of about 0.12 points on 17 pairs.
This sensitivity check does not justify excluding the failure.

## Model load

| First pass | Super stages | Of which reviews | Decision checks | Combined | Super HTTP 429 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Recovery, all 19 attempts | 60 | 24 | 0 | 60 | 44 |
| Decision, all 19 attempts | 44 | 8 | 19 | 63 | 20 |
| Recovery, 18 paired completions | 54 | 22 | 0 | 54 | 39 |
| Decision, 18 paired completions | 35 | 7 | 18 | 53 | 17 |

A stage is one logical invocation, including cancellation. HTTP retries are separate.
Totals exclude embedding and reranking. The score command summarizes saved turns.
The first-pass totals also include the failed control turn from its timing log.
Super use fell 26.7% across attempts and 35.2% on paired completions.
The combined count rose 5% across attempts. No change in account quota can be inferred.

Of 19 checks, 11 approved, seven deferred to Super and one fell back on timeout.
None directly requested investigation. The 18 successful checks took 452–501 ms.
Super received 20 HTTP 429 responses. The successful Decision checks needed no retries.

## What the reviews missed
- `863d8d` asks which parser was used. Decision approved a description of the
  comparison system with 0.955 support. The citation does not establish the parser's
  identity. One annotation accepts a refusal and another describes a candidate-generating
  parser. Recovery declined. Both scores fell from 100 to zero.
- `95af7a` asks about testing with pharmacologists. Decision assigned 0.140 support
  to No. Super approved No after escalation despite three Yes annotations.
  On `ab37ae`, an even lower 0.040 support accompanied a correct No.
  Low scores alone cannot determine the correct answer.
- `4d824b` asked for a magnitude hidden behind a formula placeholder. Decision
  deferred and the final system declined, losing the partial token match from Recovery.
  This was the only refusal among 16 unanimously answerable questions.
- `c316d7` was the sole unanimously unanswerable question. The system correctly
  declined after investigation. The previous first pass timed out on that question.
  Its later isolated retry also declined. One case cannot estimate a refusal rate.

## Reliability follow-up
The Decision request for `f37b01` timed out after 220.016 s. Super completed review
in 1.351 s. Commit `6aad93f` reserves time for generative review with an optional
check deadline of 15 s or one quarter of remaining time, whichever is shorter.
A never-returning test scorer reproduced the failure before the fix and passed
afterwards. An isolated live rerun on the patched build returned a Decision
approval in 494 ms. It did not exercise the timeout. The original 19 scores are
unchanged and the whole cohort has not been rerun on this patch.

Formatting, workspace Clippy with warnings denied, SSR Clippy and 541 workspace
tests passed. Five tests remained ignored by design. The diff review found no
new unsafe code, unchecked indexing of external values or credential logging.
Only opt-in local traces retain the benchmark text and review scores.
