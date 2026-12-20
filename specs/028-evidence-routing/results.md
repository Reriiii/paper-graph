# NVIDIA routing evaluation

**19 December 2026.** The production configuration stays on audited Super.
See the [protocol](protocol.md), [commands](quickstart.md) and
[design](../../docs/nvidia-qa-design.md). This is a public diagnostic and
a separate two-paper pilot. Neither establishes generalization.

The [follow-up review in Vietnamese](research-audit.vi.md) and
[offline replay](replay-audit.md) found that the ordering of the two pilot
arms by Evidence F1 depends on how cited excerpts map to paragraphs.
The original measurements below remain unchanged.

## Results

The primary pilot result uses the first attempt. Each missing ID receives
zero. We saved those checkpoints, retried only the technical failures, then
gave the one remaining timeout in each arm a final isolated attempt. No
scorable answer or refusal was replaced.

| Cohort and arm | Complete | Answer F1 | Evidence F1 | Answered | Abstained | Technical errors |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Diagnostic control | 19/19 | 49.915 | 38.743 | 16 | 3 | 0 |
| Witness first pass | 13/19 | 35.327 | 20.906 | 13 | 0 | 6 |
| Witness after one retry | 18/19 | 46.880 | 34.357 | 16 | 2 | 1 |
| Witness after isolated retry | 18/19 | 46.880 | 34.357 | 16 | 2 | 1 |
| Pilot control | 8/8 | 40.457 | 32.738 | 7 | 1 | 0 |
| Directed first pass | 5/8 | 23.450 | 16.071 | 5 | 0 | 3 |
| Directed after one retry | 7/8 | 32.001 | 32.738 | 7 | 0 | 1 |
| Directed after isolated retry | 8/8 | 33.043 | 38.988 | 8 | 0 | 0 |

On the 13 first-pass diagnostic pairs, answer F1 moved from 48.374 to
51.631 and evidence F1 from 34.402 to 30.556. On the five first-pass pilot
pairs, answer F1 moved from 39.016 to 37.519 and evidence F1 stayed at
25.714. Missing attempts disproportionately affected difficult questions.

The final pilot gained 6.25 evidence points and lost 7.41 answer points.
All eight scorable results used only Super draft and audit. The one question
that reached Decision and Lightning (`baaa6a`) did so during two **failed**
attempts. Both auxiliary calls succeeded on each attempt. The first turn
hit rate limits, the second timed out at 300 seconds, and the isolated retry
passed the quick audit. There is no completed routed turn here to demonstrate
a benefit from Decision. In particular, attributing the aggregate decline to
Decision would be misleading.

On `bfd55a` a compact list of baseline names became a detailed description
of each model. The best-reference token F1 dropped by 0.744 on that item
with no evidence F1 change. That single item accounts for more than the
net loss across eight questions. Both arms also answered a unanimously
unanswerable question (`de346d`). A drop in refusals alone is not a quality
gain. No blinded human adjudication was performed.

For the final 18 diagnostic pairs, answer F1 moved from 47.132 to
49.484 and evidence F1 from 35.340 to 36.265. Five answers improved and
one worsened by token F1. All seven changed answer strings occurred on
turns without a blind read. The seven completed questions with an actual
blind read retained the control answer string, including the incorrect
negative on `95af7a`. The unresolved `c316d7` attempt hit the 300-second
turn deadline twice after an initial rate limit. It remains a technical
failure worth zero in the full score. There is no evidence yet to justify
extra calls on the serving path.

### Provider work

Counts include failed turns and retries of missing questions. A Super call
is one logical generation, including blind reads and audits. HTTP 429 counts
individual responses, including transport retries. Initial degraded retrieval
counts exclude rewritten queries. Reported tokens sum all metered turn
stages including retrieval, and omit unreported usage and indexing.

| Run | Turn attempts | Super | Blind reads included | Lightning | Decision | HTTP 429 | Initial degraded | Input / output tokens |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Diagnostic control | 19 | 61 | 0 | 0 | 0 | 47 | 1 | 303844 / 33787 |
| Witness including retries | 26 | 100 | 14 | 0 | 0 | 104 | 11 | 450160 / 73157 |
| Pilot control | 8 | 27 | 0 | 0 | 0 | 30 | 3 | 128887 / 17564 |
| Directed including retries | 12 | 36 | 3 | 2 | 2 | 45 | 2 | 191365 / 21189 |

The scorer's timing section only covers saved rows. The table above uses
the per-attempt stderr logs, which also include failed turns. The first
witness pass alone encountered 84 HTTP 429 responses, including two
terminal failures on optional blind reads. The later fallback lets a
transient failure of that optional read proceed to generative review. It
still propagates cancellation, budget and authorization failures.

## What the traces show

- In the 19-question control the first hybrid ranking overlapped 41 of 49
  mapped reference paragraphs across questions. The selected passages
  retained 38 and the first model window retained 38. At least one overlap
  remained in all 17 questions with mappable references. The final cited
  spans overlapped a reference in 11 of 15 applicable answered questions.
  A partial overlap does not prove that the exact value or supporting claim
  survived. Other valid citations are possible.
- In the eight-question control the same counts were 25, 21 and 17 of 25.
  On `afad38`, six paragraph matches became three after selection and zero
  in the first window. The current packing algorithm expands each passage in
  rank order and takes the first 32 excerpts. The first seven passages filled
  that window. Test evidence distribution across passages before increasing
  model calls. This observation is exploratory and was made after launch.
- The reference for `4d824b` overlapped the window, but the quantitative value
  had been replaced by a formula token. The missing expression cannot be reconstructed from the marker. Keep original-source recovery distinct from generative review.

## Fixed-state lookup probes

The same two failed quick-audit windows from the 19-question control were
reconstructed without the candidate or reference annotations. Each was sent
to Lightning alone, Lightning with shadow Decision, and Decision followed by
constrained Lightning. All six Lightning and four Decision requests returned
HTTP 200. All six proposed `search`. Decision selected it with weights
0.751 and 0.901 on the two states. These are routing weights, not accuracy
estimates. No proposed tool was executed in this test. One shadow query
included `INLINEFORM0` despite instructions. The subsequent guard rejects
such queries when the public adapter reports unresolved formulas.

## Public visual probe

On QASPER `1611.02378`, question `818c85`, neither image arm produced a
scorable prediction. The Parse call timed out at 20 seconds. A separate
request for the same public PNG received no bytes within 85 seconds.
Super VL returned HTTP 503 and 429 on the original pixels in both arms.
These are technical failures, excluded from text quality. No visual
accuracy or hosted Parse compatibility is established. Offline tests cover
response validation, isolation of the layout hint and refusal to publish
an unverified transcription.

## Reproduction boundaries

| Run | Build | Executable SHA-256 |
| --- | --- | --- |
| 19 control | `d88722b` | `D09317C72213BAFEA55A855CA4A489DC3CF88E63C9E910712F1874DA1FD0A55E` |
| 19 witness | `ef25819` | `3457F0D58CF3292F3769722EDACEF62F8B3C7895702EB9475DD9217013266D76` |
| Both pilot arms and both visual probes | `7c4bd53` | `8FE56AAF238B16EDE8B4A4E7B39A0D8FA710BA52737024A9ADAF929AB9596F1F` |

QASPER test v0.3 SHA-256 is
`6E29AD410E6E39AA1936017FB965B30A20EB2E7751997F55B97C9D281AA884E5`.
The scorer is `d36323e`. All runs used hosted NVIDIA endpoints and the same
local dataset. Index preparation is outside turn timing. Retries reuse the
same arm executable, skip completed IDs and rebuild the in-memory index.
The witness diagnostic and pilot overlapped in time. Provider throttling
and rerank timeouts confound speed and answer comparisons. The separate
blind request uses the same Super weights, with no previous draft, verdict
or feedback. It is not independent model diversity.

The witness build predates the formula annotation. The pilot includes that
annotation but predates the worker query guard, the transient witness fallback
and the checkpoint fingerprints. The later fixes were tested offline. Do not
attribute old-build scores to those fixes. New checkpoints reject a different
binary or dataset, and the scorer rejects mixed arms. The experiment does
not change the web policy, the paused 200-question job or any user uploads.
