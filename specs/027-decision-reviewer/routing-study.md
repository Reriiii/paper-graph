# Which decisions belong to which model?

Follow-up to [Experiment B](results.md), 19 December 2026.
The [design proposal](../../docs/nvidia-qa-design.md) uses the following observations.
No new QASPER run was made for this analysis.

## Where Super calls went

I matched the question IDs in the archived Adaptive v2 and Decision results and grouped
both sets by the **observed outcome of the Decision run**. The groups are diagnostic.
They were selected after seeing the results and cannot estimate a causal effect.

| Group in B | Questions | Super in v2 | Super in B | Decision in B | Combined in B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Directly approved by Decision | 11 | 24 | 11 | 11 | 22 |
| Other published answers | 6 | 18 | 16 | 6 | 22 |
| Final refusals | 2 | 8 | 17 | 2 | 19 |
| Total | 19 | 50 | 44 | 19 | 63 |

These are logical text-generation and Decision stages, excluding retries, indexing,
embedding and reranking. The comparison with v2 gives **12% fewer Super calls and
26% more combined calls**. The earlier 26.7% reduction used Recovery as the control.
Counting requests does not measure GPU utilization, price or account quota.

- All 11 approvals came from the quick path. The four full-path checks all deferred
  to Super. No check directly sent a question to investigation. A low score on a
  full proposal only routes to the existing review. The reviewer receives the
  draft and excerpts without the specific cause of the low score.
- The two declines consumed 17 of 44 Super calls and all ten executed rewritten
  searches. For the formula question the count of seen excerpts plateaued at 54 of
  57. For the rules question it plateaued at 69 of 136. These are counts before
  proposed actions. An action can be rejected before retrieval. New terminology
  alone is a poor proxy for new evidence.
- Against v2, the largest answer losses came from the parser and pharmacologist
  questions. Both moved from 100 to zero. A post-hoc removal of both gives
  49.18 vs 50.35 Answer F1 and 36.90 vs 40.82 Evidence F1 on the remaining 17.
  Keep both cases in the primary comparison. Their influence makes the ordering
  unstable, and the missing gold paragraph in a final answer cannot tell us
  whether the reader ever saw it.
- The existing quote audit could uniquely map 23 of 56 B citations to one
  normalized paragraph. V2 mapped 30 of 57. For each run, one mapped reference
  quote on `6c9b3b` was lost in passage-overlap export. Ambiguous, repeated or
  cross-paragraph quotes can fail this diagnostic even when grounded. Record
  actual offsets before changing the scorer.

### Reproduction from local archives

Use the [scorer](../../crates/notebook/examples/agentic_score.rs) with
`43 6 --timings --quotes` separately on
`data/benchmarks/026-eval/old-adaptive2-43-6.jsonl` and
`data/benchmarks/027-eval/decision-review-43-6.jsonl`. Match on full question ID
and text. In B, group rows with an approve route first, then group remaining
rows by answered or not_found. Count quick_synthesis, quick_support, decision,
review, recovery, synthesis and support in trace.timing.samples as Super. Count
decision_review separately. Use the same ID groups for v2. Raw archives remain local.

## Hosted interface checks

The [Decision API](https://build.nvidia.com/nvidia/nemotron-3.5-decision-8b/modelcard)
accepted ten synthetic choice requests over the hosted systemone route. Each state
contained a question, a vertical bar and a short passage. The application supplied
a fixed menu. Read means send the evidence to a reader. Search means find more
text. Inspect means check an authorized original for a missing visual value.
**No option can publish, refuse or authorize the transfer of a page.**

| Synthetic evidence | Expected | Selected | Top score |
| --- | --- | --- | ---: |
| Parser question, only an older comparison system described | search | search | .992 |
| Same comparison plus the actual candidate-generating parser | read | read | .887 |
| Error reduction is INLINEFORM0, original available | inspect | read | .990 |
| Error reduction is 12%, original available | read | read | .998 |
| Clinician testing question, archived records only | search | search | .515 |
| Same records plus four clinicians testing the system | read | read | .999 |
| Follow-up with the literal unresolved formula in brackets | inspect | inspect | .906 |
| Follow-up with original marker and explicit missing-formula metadata | inspect | inspect | .995 |
| Known 12% value with a gap in a different paragraph | read | read | .998 |
| Explicit statement that no clinicians used the system | read | read | .999 |

The last four examples followed inspection of the first six. The added metadata
was part of the synthetic input string. Separate typed metadata in production
still needs a test. The scores are option weights from individual requests.
They provide no estimate of calibration, routing accuracy on papers or improvement
over a generator. A threshold of .90 would have missed a correct parser route
and trusted the missing formula. No such cutoff is proposed for routing.

A separate synthetic [Lightning](https://build.nvidia.com/nvidia/nemotron-3.5-lightning-30b-a3b/apireference)
request used chat completions with thinking disabled, temperature zero and a
strict schema with action in grep/search plus query. It returned HTTP 200 and the
expected grep action with the exact Cedar-7 literal. No tool was executed.
This establishes interface compatibility for one request only. No page was sent
to Parse and no real user material was sent to any model.
