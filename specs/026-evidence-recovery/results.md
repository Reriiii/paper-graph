# Evidence recovery diagnostics

See the [paired comparison on 19 archived questions](paired-19.md) for the follow-up test.

These are four deliberately selected QASPER v0.3 questions from the earlier 30–12 cohort.
They are debugging probes during development. They do not estimate performance on the paused
200-question run. The scorer matched full question IDs to the earlier Adaptive V2 predictions.
Times cover the completed turn, excluding indexing, failed attempts and earlier retries of a job.

## Text-only probes

| Question ID prefix | Earlier Adaptive V2 | Recovery | Answer F1 | Evidence F1 | Seconds |
| --- | --- | --- | ---: | ---: | ---: |
| 726c5c | Declined | Reschke CRF, Reschke Noisy-OR, Reschke Best | 1.000 | 0.714 | 27.24 |
| bfcbb4 | Declined | Declined with missing_fact | 1.000 | 1.000 | 44.99 |

The first query returned no hits. A rewritten hybrid search recovered the comparison passage.
On the inference-time question the review distinguished training time from inference time.
The recovery call found no productive lead. All annotators marked it unanswerable. This is
one negative control. It cannot establish a hallucination rate or a general latency improvement.

## Table probes

Both prior text-only predictions declined. With previously reviewed table transcripts supplied as
additional source material in the separate `nvidia-super-tables` mode, the results were as follows.

| Question ID prefix | Result | Answer F1 | Evidence F1 | Seconds |
| --- | --- | ---: | ---: | ---: |
| 818c85 | Listed all eight categories | 1.000 | 1.000 | 12.07 |
| fcdbaa | 54.82 overall | 0.250 | 1.000 | 58.05 |

The bare score matches the overall value but omits the component scores in other annotations.
The scorer uses token overlap. The transcript mode changes the available evidence and uses the
full Super reader. These two answers do not validate the live image path.

## Live image checks and failure handling

The first runs repeatedly searched text and declined. Supplying the visual index led the reader
to call inspect. A full caption instead of a canonical label initially prevented resolution.
After parsing the printed label, both probes reached vision_read. The final image requests failed
after retries. Separate checks of the NVIDIA endpoint returned HTTP 429 and HTTP 503, with the
latter reporting temporarily unavailable content safety screening. Neither technical failure was
saved as an unanswerable prediction. A successful end-to-end hosted vision check is still pending.

Run the [validation commands](quickstart.md) with an empty or isolated checkpoint for each build.
The agent traces, including reviewer gaps and generated queries, stay in local diagnostic files.
Web requests emit only stage metadata for this instrumentation. HTTP status history was added
after the probes. Existing records do not contain that field.

## Offline verification

Formatting and Clippy passed, including a separate server-side Clippy check. The final workspace
test run passed 537 tests. The scripted regressions cover rewritten searches, reviewer recovery,
invalid verdicts, partial persistence, missing visual access, original image citations and label
resolution across papers. The Windows diagnostic executable ran after boxing the nested futures.
