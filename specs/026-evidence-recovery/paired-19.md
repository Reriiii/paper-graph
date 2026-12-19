# Recovery on the 19 archived QASPER questions

**Decision. Keep recovery experimental.** The first pass lost 9.37 Answer F1 and
6.45 Evidence F1 points against archived Adaptive v2. The three previous refusals
became one partial response with an unresolved formula, one refusal, and one timeout.
None became a complete answer.

## Protocol

On 2026-12-19, the build at `3110293` ran one text-only NVIDIA Super job on sorted
QASPER test paper offsets 43–48. These are exactly the 19 IDs in the
[025 sensitivity check](../025-qa-performance/adaptive2.md#paired-observations).
All three historical modes had degraded reranking for the two questions at offset 42.
The exclusion was fixed before this run. The 200-question job remained paused.

We filtered each archived 42–48 prediction file to those same 19 IDs, checked
question text and rescored every mode using the same scorer. Scores are best
reference token and paragraph overlap on a 0–100 scale. No image or transcript
was added. Nemotron Super served both reader and reviewer, with Embed 8B and
Rerank 8B. Historical runs and this run used different serving windows.
This small development comparison cannot isolate provider variation from code changes.

| Mode | Saved | Answers incl. partial | Declined | Errors | Answer F1 | Evidence F1 | Median s | p95 s | Sum of turn seconds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard | 19 | 16 | 3 | 0 | 47.71 | 33.76 | 38.00 | 147.68 | 1016.52 |
| Adaptive v1 | 19 | 16 | 3 | 0 | 49.62 | 42.74 | 5.59 | 119.04 | 565.40 |
| Adaptive v2 | 19 | 16 | 3 | 0 | 54.53 | 43.54 | 6.57 | 117.45 | 493.27 |
| Recovery | 18 | 17 | 1 | 1 | 45.16 | 37.09 | 31.07 | 300.02 | 1272.57 |

The first pass counts a failed question as zero on both F1 measures. Latencies
include the logged 300.019 s failure, exclude indexing and use nearest-rank p95.
At n=19 p95 is the maximum. Saved turns alone have median 30.35 s and p95 224.36 s.

## Paired observations

Compared with v2, Answer F1 improved on 5 IDs, fell on 4 and tied on 10.
Evidence F1 improved on 2, fell on 3 and tied on 14. Four turns finished faster.
On the 18 IDs completed by both, v2 scored 52.00 / 40.40 against 47.67 / 39.15.
All 19 initial reranks succeeded. Two rewritten searches on the same question
(`863d8d`) had cancelled reranks. Excluding that ID as well as the timeout
leaves 17 pairs with 49.18 / 36.89 for v2 and 44.59 / 35.57 for recovery.

| ID prefix | Recovery outcome | v2 Answer | New Answer | v2 Evidence | New Evidence | v2 s | New s |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| bb7c80 | answer | 0.00 | 0.00 | 0.00 | 0.00 | 3.14 | 2.99 |
| 6c4e1a | answer | 21.43 | 22.54 | 50.00 | 50.00 | 7.08 | 9.19 |
| 95af7a | answer | 100.00 | 0.00 | 100.00 | 22.22 | 117.45 | 81.65 |
| ab37ae | answer | 100.00 | 100.00 | 66.67 | 66.67 | 35.19 | 28.76 |
| 6c9b3b | answer | 55.00 | 57.14 | 33.33 | 33.33 | 6.57 | 9.68 |
| 714135 | answer | 31.03 | 31.30 | 22.22 | 22.22 | 4.03 | 6.95 |
| 4d824b | partial | 0.00 | 37.50 | 0.00 | 40.00 | 109.40 | 224.36 |
| 02a5ac | answer | 80.00 | 57.14 | 100.00 | 100.00 | 3.40 | 56.50 |
| 863d8d | declined | 100.00 | 100.00 | 100.00 | 100.00 | 33.45 | 219.66 |
| d5c393 | answer | 0.00 | 0.00 | 0.00 | 0.00 | 34.88 | 51.70 |
| 11a3af | answer | 100.00 | 100.00 | 33.33 | 33.33 | 5.80 | 29.64 |
| 07a214 | answer | 66.67 | 66.67 | 50.00 | 50.00 | 3.84 | 6.40 |
| 4cf05d | answer | 100.00 | 100.00 | 0.00 | 28.57 | 41.80 | 60.83 |
| 7380e6 | answer | 13.79 | 19.51 | 66.67 | 66.67 | 4.70 | 33.21 |
| f37b01 | answer | 30.30 | 30.30 | 80.00 | 66.67 | 4.36 | 31.07 |
| f1f7a0 | answer | 24.49 | 24.49 | 25.00 | 25.00 | 4.45 | 16.05 |
| b6f4fd | answer | 13.33 | 11.43 | 0.00 | 0.00 | 5.33 | 78.20 |
| 3614c1 | answer | 100.00 | 100.00 | 0.00 | 0.00 | 27.80 | 25.71 |
| c316d7 | timeout | 100.00 | 0.00 | 100.00 | 0.00 | 40.61 | 300.02 |

## What changed on the difficult questions

- `95af7a` flipped from Yes to No against three Yes annotations. The reviewer
  accepted No on evidence describing a retrospective benchmark. Another passage
  describes testing in daily practice with a qualitative reduction in workload.
  The data does not establish a timed user study. The approval skipped recovery.
- `4d824b` is the only unanimously answerable question previously declined.
  Both cited passages substitute `INLINEFORM0` for the percentage. Recovery
  published the placeholder in a partial answer and received 37.50 Answer F1
  from token overlap. The requested magnitude is still missing. A useful response
  would report the direction and explain that the numeric value is unavailable.
- `863d8d` asked which parser was used. The agent saw 53 of 57 excerpts and
  searched twice after review. The reviewer demanded a proper name even though
  one reference accepts a functional description. The other reference accepts a
  refusal, giving both modes full marks. The extra work cost 186.22 s.
- `c316d7` was the sole unanimously unanswerable question. A rewritten search
  led to a 210.84 s reader call with four throttled attempts and an invalid
  response. Synthesis consumed another 70.54 s. The deadline cancelled final
  verification. This is a processing failure.

## Latency diagnosis

Nine quick turns consumed 193.74 s. Ten full investigations, including the timeout,
consumed 1078.83 s (84.8%). Three rewritten searches across two questions took
26.69 s in total, including retrieval. The run logged 60 generation stages versus
50 on v2. Timing records captured 44 HTTP 429 and one HTTP 502 response.
Retry waits consumed 360.39 s (28.3% of turn time), versus zero logged on v2.
Other elapsed time includes model processing, transport and unobservable provider
queueing. It cannot all be attributed to the agent loop.

## Isolated retry

A separate invocation of the same build for `c316d7` returned Unanswerable after
seven searches and 80.00 s. Scoring that file alongside the 18 initial predictions
gives 50.42 Answer F1 and 42.35 Evidence F1, still below v2. The 17 answers include
one partial. The two refusals both match an annotation. The initial timeout remains
in the primary comparison. No checkpoint was overwritten.

## Reproduction

Use a clean checkpoint directory and the setup in the [validation guide](quickstart.md).
The first command sends the public text to NVIDIA. The second scores every ID,
including missing predictions. Use the stderr log to include failed-turn latency.

```powershell
& target/debug/examples/agentic_eval.exe 43 6 6200 recovery 2> data/benchmarks/026-eval/recovery-43-6-first.log
& target/debug/examples/agentic_score.exe 43 6 --timings --quotes data/benchmarks/026-eval/recovery-43-6.jsonl
```
