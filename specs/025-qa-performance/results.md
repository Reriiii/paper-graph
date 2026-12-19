# NVIDIA QA latency and reliability on 19 December 2026

Keep standard Super reasoning in the app. Adaptive reduced median time by
81% against the resumed control, but lost 3.94 Evidence F1 points and
timed out once. No configuration met every target. Keep direct modes
in the diagnostic until validated on unseen papers.

## Same 43 questions, different reasoning settings

The [024 diagnostic](../024-nvidia-grounded-qa/results.md) and these
runs use the same 12 public QASPER test papers at sorted offsets 30–41.
This development sample has 38 unanimously answerable questions, one
unanimously unanswerable question and four with mixed labels. It cannot
establish leaderboard performance or reliability on unfamiliar sources.

Every mode used NVIDIA Nemotron 3.5 Super VL 120B for both roles,
3.5 Embed 8B and 3.5 Rerank 8B. The reader and reviewer issued separate
requests to the same model. Hosted load varied and runs overlapped.
Only public fixture content went to NVIDIA for this comparison.

| Mode | Saved | Answers | Abstentions | Refused on answerable | Answer F1 | Evidence F1 | Median | p95 | Max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Standard, resumed | 43/43 | 37 | 6 | 4/38 | 59.811 | 60.543 | 20.65 s | 141.00 s | 223.53 s |
| Direct reviewer | 42/43 | 17 | 25 | 23/38 | 34.349 | 36.899 | 12.57 s | 87.32 s | 300 s |
| Direct reader and reviewer | 43/43 | 14 | 29 | 26/38 | 30.386 | 28.261 | 6.92 s | 18.85 s | 29.76 s |
| Adaptive | 42/43 | 37 | 5 | 3/38 | 61.112 | 56.608 | 3.91 s | 62.19 s | 300 s |

The standard process stopped during review of its last question. Before
resuming, it had 42/43 saved, 57.486 Answer F1 and 58.217 Evidence F1
with the missing row scored zero. The last question took 6.96 s on
restart. The table excludes time lost to that interruption. The two
actual model timeouts in the other modes remain missing and received
zero. No timed-out predictions were replaced.

F1 uses best reference token and paragraph overlap on a 0–100 scale.
Latency excludes paper indexing and browser rendering. The median
is the middle observation and p95 uses nearest rank. The table counts
a model timeout at the 300 s deadline. The [scorer](../../crates/notebook/examples/agentic_score.rs)
only sees saved latencies. On saved rows alone the direct reviewer
had 11.86 s median and 67.73 s p95, while adaptive had 3.88 s median
and 30.91 s p95. Excluding that timeout changes the conclusion about
adaptive p95.

Targets were 10 s median, 45 s p95, 90 s maximum, at least 99%
completed, Answer F1 ≥62 and Evidence F1 ≥59. One missing row reduces
completion to 97.7%. Even 43/43 cannot establish 99% reliability on
future questions. The archived 024 run scored 62.824 and 59.225 F1
with 23.27 s median and 121.94 s p95. It allowed two turns beyond
300 s and used a different serving window.

## Where the time went

Of 1,796.3 s on saved standard turns, reader and synthesis requests
took 821.8 s, reviewer and support requests 849.7 s, and retrieval
124.5 s. The four generation stages accounted for 93.1% of elapsed
time. No retries were recorded. Buffered responses cannot separate
provider queueing from generation or transport. Tool loops add more
requests to that same path.

Direct verdicts were fast but frequently rejected answers. On a
question about a total across two groups, standard reasoning returned
269 in 104.85 s. Direct reader and reviewer abstained in 7.70 s. The
local arithmetic took less than one millisecond. In adaptive mode
the quick check declined the proposal and the full fallback approved
only 106 after 231.76 s. Review missed the second group.

Adaptive accepted 35 answers in the first two calls, all under ten
seconds. Of eight full investigations, seven completed and one hit
the deadline after a revision, a search and an invalid reader response.
Its cancelled synthesis had already consumed 102 s. The direct reviewer
experiment lost a different question after two invalid calculations
and an invalid reader response. Neither timeout had a recorded retry.
Compared with standard, adaptive improved per-question Answer F1 on
11 questions, lost on 10 and tied on 22. The 1.30-point aggregate
gain is insufficient to claim a consistent quality improvement.

## Changes enabled in the application

- Reuse only numeric query vectors and aligned rerank scores on the same
  client and topic. Digests cover model, query, ordered passage text and
  field boundaries. Entries expire for lookup after five minutes, are
  removed lazily and share a 32-entry capacity. Check scope again and
  regenerate answers, reviews and citations.
- Allow 8 s for NVIDIA query embedding and 12 s for optional reranking.
  Keep usable keyword or fused candidates on failure. Degraded retrieval
  may change which evidence reaches the reader. Existing reader token
  limits and the overall 300 s web deadline remain in place.
- Repeating the same action on unchanged evidence after repair now
  leads to fresh synthesis and review. Search results that reveal new
  evidence still allow further tool use. Calculator feedback explains
  the supported integer operations.
- Record bounded timing data. The first visible event follows
  validation and persistence. HTTP headers do not measure time to first
  generated token.

## Validation boundaries

Standard and direct comparisons started before optional timeouts and
cache reuse. Adaptive included query reuse and optional timeouts.
Score reuse, the repeated-action fix and first-visible instrumentation
landed later. These comparisons do not measure the final web build
end to end.

A separate final-build probe of the question that timed out with
the direct reviewer took 164.75 s with standard reasoning. The answer
interpreted dataset length as a time span. Answer F1 was zero and
Evidence F1 was 66.67. This probe did not demonstrate a repair speedup
and was excluded from the comparison.

A separate NVIDIA smoke test ran three synthetic queries over 24 short
passages. Query embedding plus reranking took 1.285, 0.754 and 4.436 s
cold. Immediate repeats took 56, 106 and 104 microseconds. Each repeat
returned identical numeric results with two cache hits and zero provider
calls. This measures retrieval only. Different queries, topics, candidate
order or passage content can require fresh work.

Formatting, strict workspace Clippy and 527 workspace tests passed.
The SSR suite passed 146 tests when run sequentially after the workspace
tests. The PDF subprocess test failed during an overlapping run when
the non-SSR binary occupied the shared path. SSR Clippy, WASM hydration
checks and cargo audit also passed. Run gates sequentially in a shared
target directory.

[Reproduction and timing definitions](quickstart.md) · [Adaptive v2 on both cohorts](adaptive2.md)
