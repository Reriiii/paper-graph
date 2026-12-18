# Agentic QA diagnostic · 18 December 2026

**Keep the existing chat default.** The opt-in path runs through
`AskService::run_agentic`. The reader and reviewer used separate requests
to the same Qwen model. A second request can repeat the first one's errors.

## Protocol

The 43 questions come from papers 30 through 41 in sorted QASPER v0.3
test ID order, the [022 diagnostic subset](../022-bounded-reasoning/results.md).
One selected paper per question. These questions informed changes to the
implementation. No held-out gain or leaderboard result can be inferred.

The [runner](quickstart.md) uses a Colab T4, llama.cpp b13304,
Qwen2.5-7B-Instruct Q4_K_M, 8192 context, temperature zero, seed 22 and
Qwen3-Embedding-0.6B Q8. We reused the archived baseline predictions
whose answers and passage links survived the 022 replay. Raw Answer F1
strips source markers. Direct F1 uses the first line to check sensitivity
to explanations. Evidence F1 uses the same chunk to paragraph overlap
mapping as the baseline. Each metric takes its best reference. Service
errors score zero on all metrics. A completed abstention scores as
Unanswerable with no predicted paragraphs.

| Run | Answered | Abstained | Errors | Raw F1 | Direct F1 | Evidence F1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 022 baseline | 24 | 19 | 0 | 27.14 | 32.96 | 43.03 |
| Initial prototype | 24 | 0 | 19 | 31.66 | 31.66 | 25.76 |
| 57d618b | 1 | 7 | 35 | 5.46 | 5.46 | 7.91 |
| 224aef0 | 26 | 17 | 0 | 39.64 | 39.64 | 41.29 |

Across the 38 questions where every reference was answerable, each
version (022 and 224aef0) declined 15. Six prior refusals became answers
and six prior answers became refusals. Coverage alone says nothing about
the correctness of those changes.

Paired document bootstrap with 10,000 draws of 12 papers with replacement,
xorshift64 seed 23 and pooled question scores gave the following differences
in percentage points. These intervals describe variation within a reused sample.

| Metric | 224aef0 minus baseline | 95% interval |
| --- | ---: | ---: |
| Raw answer | +12.51 | −1.45 to +25.54 |
| First line | +6.68 | −6.69 to +20.27 |
| Evidence | −1.73 | −13.69 to +8.68 |

## Evidence controls

For all 26 published answers, a separate application of the final binary
support prompt kept the question and proposed answer fixed. It used only
the displayed excerpts with local IDs reassigned in order. The model
accepted 22 of 26 original sets and zero of 26 after replacing every
excerpt with the same unrelated pottery sentence. This control measures
sensitivity to gross mismatch. A plausible subtotal or partially supported
list can still pass. The four original sets rejected on recheck were
3c414f7f, 31b9337f, 2e468820 and 29742374. These rechecks had less context
than the live review. In 31b9337f the question asks for five tasks and
the proposed list is incomplete. Do not interpret 22/26 as accuracy.

## Failure analysis

- The first prototype stopped on 15 repeated actions and 4 invalid model
  responses. In an isolated probe, the model reversed excerpt IDs and values,
  and even tried to calculate a description of a fluency metric. A valid
  calculation of one operand also exposed an incomplete answer. We changed
  the interface to ordinary integer expressions with separate source IDs.
- At 57d618b, all 35 service errors were action cycles. A diagnostic replay
  showed an abstain action carrying the answer Yes. A system that throws
  away the value and asks the same question can reproduce the same mistake.
- At 224aef0, a cycle, contradictory abstention or invalid action or verdict
  triggers fresh synthesis without the reader's proposed tool calls. A
  separate support check must authorize publication. The original scoped
  excerpts and commit-time source validation still apply.
- In question 1e11e744 two references give 269 hand-crafted templates and a third lists the operands.
  The final model returned 163 from the in-house KB and omitted 106 from
  Freebase. The arithmetic fixture proves the executor can add two linked
  operands. The reader still has to identify both groups. The reviewer
  failed to catch the omission.

## Operational notes

The initial evaluations and targeted probes shared a single GPU. The final
run saved 20 questions before the earlier runner stopped its two inference
servers. Four in-flight or subsequent questions and five paper embedding
requests encountered service unavailability. We restarted both servers and
resumed from the checkpoint with the same binary. The scores count one
result per question after resume. The initial 20 JSON records remained
unchanged. All 43 IDs were unique. Median elapsed time per saved question
was 16.8 seconds, excluding initial paper embedding. Timings under shared
load cannot be used for an isolated latency comparison.

The combined logs record seven searches, two excerpt opens, one successful
arithmetic execution and 19 fresh syntheses. With so many fallbacks, the
aggregate result cannot establish an advantage for tool use. Next compare
direct synthesis plus the same reviewer with this loop on identical
retrieved evidence. Include near-miss controls with a missing group, a
swapped dataset and a contradicted quantity. Evaluate on fresh documents
before promoting the feature.

## Verification

Colab CPU ran `cargo xtask check` on the final Rust sources. Formatting,
workspace Clippy with warnings denied, SSR and WASM Clippy passed. Workspace
tests passed 511 with 4 ignored. SSR tests passed 143 with 3 ignored.
The suites overlap. Offline fixtures cover a rejected subtotal followed
by grep and calculation, unsupported claims, inconsistent outputs,
cycles, malformed citations, cancellation, deadline and out-of-topic IDs.
