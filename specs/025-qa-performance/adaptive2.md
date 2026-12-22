# Adaptive verification experiment, 19 December 2026

**Keep Standard in the app.** Both adaptive modes answer a typical
question in seconds. The second version fixed an invalid answer but
did not consistently improve answer quality, tail latency or completion.
No variant met all [025 targets](spec.md).

## Comparison

The development set contains 43 QASPER questions from 12 papers at
sorted offsets 30–41. A second set contains 21 questions from the next
seven papers, offsets 42–48. The second set was fixed before the v2
comparison. Its 18 unanimously answerable questions leave very little
coverage of refusals. Neither cohort represents a leaderboard test.

| Cohort | Mode | Saved | Answered | Abstained | Answer F1 | Evidence F1 | Median | p95 | Max |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 43 | Standard, resumed | 43/43 | 37 | 6 | 59.81 | 60.54 | 20.65 s | 141.00 s | 223.53 s |
| 43 | Adaptive | 42/43 | 37 | 5 | 61.11 | 56.61 | 3.91 s | 62.19 s | 300 s |
| 43 | Adaptive v2 | 42/43 | 37 | 5 | 57.19 | 57.90 | 4.93 s | 67.61 s | 167.18 s |
| 21 | Standard | 21/21 | 18 | 3 | 48.44 | 33.72 | 38.23 s | 147.68 s | 187.01 s |
| 21 | Adaptive | 21/21 | 18 | 3 | 50.55 | 41.85 | 4.41 s | 83.18 s | 119.04 s |
| 21 | Adaptive v2 | 21/21 | 18 | 3 | 54.82 | 42.57 | 5.80 s | 109.40 s | 117.45 s |

The two earlier rows on 43 questions come from [the original
comparison](results.md). The interrupted Standard run resumed on the
last question. V1 ran on the prior 025 build for the 21 new questions. V2 and the new Standard control used
the same frozen binary. All use hosted NVIDIA Super, Embed and Rerank.
The runs overlapped and provider load varied. Differences in latency
are observed wall times, not a controlled inference speed benchmark.

Missing answers score zero. The table includes failed attempts in the
latency distribution. In particular, the v2 failure on the development
set took 167.177 s. Counting only saved predictions would give 4.81 s
median and 60.78 s p95. Indexing and UI rendering are excluded. The
scorer still uses the original paragraph-overlap rule. No isolated
retries were substituted into the results.

## What changed

V2 keeps the two direct Super calls. The reader receives a more explicit
instruction about answer type and scope. The reviewer separately checks
responsiveness, completeness, citation support and contradictions.
Publication requires all four checks to agree and an empty gap. The
reader can investigate a rejection using the existing evidence window,
the selected IDs and up to 240 characters of untrusted feedback. An
empty quick draft or invalid metadata can still trigger a full read
without a gap. The full tool loop shares the turn deadline and budget.
Punctuation-only answers are rejected on both paths in v2. This
diagnostic text constraint can also reject legitimate symbol-only
answers. Web requests use neither experimental mode.

## Paired observations

- On 43 questions v2 improved Answer F1 on 9, lost on 11 and tied on
  23. Evidence F1 improved on 5 and fell on 2. Both variants completed
  35 fast answers. V2's longest fast answer took 9.82 s. Its remaining
  eight attempts, including the error, consumed 531.41 of 695.32 s.
- Against Standard on 21 questions, v2 improved Answer F1 on 8, lost
  on 2 and tied on 11. It was faster on 18 questions. The three modes
  each gave 18 answers and three abstentions. All declined one of the
  18 unanimously answerable questions. Standard used 1,268.76 s.
- Against adaptive v1 on 21 questions v2 improved Answer F1 on 4,
  lost on 6 and tied on 11.
  Removing the single largest gain (`95af7a`) as a sensitivity check
  changes 50.55 vs 54.82 to 53.07 vs 52.56. This is not a stable win.
  V2 was slower on 14 questions but used 500.12 s in aggregate against
  571.36 s for v1. Eight deep investigations consumed 440.57 s in v2.
- Rerank returned errors on the first two questions of the second set
  for all three modes. Hybrid retrieval retained its ordering. Excluding
  both questions leaves 19 with Answer F1 of 47.71, 49.62 and 54.53
  and Evidence F1 of 33.76, 42.74 and 43.54 for Standard, v1 and v2.
- On the development set `a9cae5` changed from a comma to the correct
  count of 3 in 4.00 s. On `1e11e7` v2 returned both counts, 106 and
  163, without the total 269. On `31b933` v2 accepted three examples
  for a request for five tasks. V1 had timed out. Neither answer
  establishes the requested set. Future tests should distinguish a
  complete enumeration from a paper giving only illustrative examples.
- The optional quote check flagged one omitted reference citation for
  each adaptive mode on each cohort. It cannot infer entailment or
  resolve every quote that spans paragraphs. On the 43-question set
  `dde29d` gained a full Evidence F1 point by abstaining where references
  contained no evidence, even though the prior binary answer was correct.
  This accounts for more than the aggregate evidence improvement.

## Isolated repair probe

On `65e26b` the v2 reviewer returned an invalid response. Final synthesis
then failed the one-to-ten evidence ID check. The dedicated
`adaptive2-repair` probe allows one more synthesis with the validation
issue and the original evidence, keeping review and the global deadline.
The separate run took 152.15 s, answered Yes and scored 1.0 answer /
0.5 evidence on this ID. Synthesis returned usable IDs immediately on
this run. Only the offline fixtures exercised repair and repeated failure.
Do not infer a live improvement from this retry.

## Reproduction

Use [the profiling guide](quickstart.md). Run `adaptive2` on both cohorts
and `adaptive` and `profile` on the second. For the isolated probe use

```powershell
& target/debug/examples/agentic_eval.exe 30 12 600 adaptive2-repair 65e26b15e087bedb6e8782d91596b35e7454b16b
```

Raw checkpoints stay in the ignored data directory. They contain public
questions, answers and quoted passages. No private uploads were used.

## Verification

Workspace formatting and strict Clippy passed. All 530 workspace tests
and three scorer tests passed. One parallel SSR run hung on a workspace
bookmark test. Its process was stopped. Both workspace route tests and
all 146 SSR tests passed on a serial rerun. The cause of the hang is
unresolved.

The next evaluation should check completeness of lists and totals
against the original source, including tables, on additional unseen
papers. Keep the text-only scores above as the baseline.
