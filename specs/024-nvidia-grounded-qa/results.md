# NVIDIA grounded QA diagnostic, 18 December 2026

## What ran

We reused the [023 sample](../023-agentic-qa/providers.md) of 43 questions
on 12 public QASPER v0.3 test papers, sorted offsets 30–41. The sample
informed development. It cannot establish a leaderboard score or performance
on unseen papers. Only the public fixture went to NVIDIA during this test.

The previous hosted runs started with archived retrieval hits. This time
the local Rust harness chunked and indexed each paper with Nemotron 3.5
Embed 8B, embedded the query separately and used Nemotron 3.5 Rerank 8B
on scoped hybrid candidates. The agent could search and open text.
Reader and reviewer made separate calls to the same configured model.
No cross-provider fallback or model mixing occurred. Multiple parts of
the system and serving conditions changed together.

Answer F1 measures best-reference token overlap. Evidence F1 measures
paragraph overlap. Each has a 0–100 scale and may match a different
reference. Missing predictions receive zero. An abstention predicts
Unanswerable with no evidence. Of 43 questions, 38 are unanimously
answerable, four have conflicting labels and one is unanimously
unanswerable. This sample gives weak evidence about unsupported answers.
Time is per saved decision in seconds, including in-request retries and
excluding indexing, failed attempts before resuming and the UI.

## All 43 questions

| Run | Answers | Abstentions | Missing | Answer F1 | Evidence F1 | Median | p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 023 archived Qwen2.5 7B | 26 | 17 | 0 | 39.64 | 41.29 | 16.8 | 60.0 |
| 023 Ultra | 37 | 6 | 0 | 43.66 | 52.66 | 9.9 | 27.2 |
| 023 Qwen4 | 39 | 3 | 1 | 54.62 | 52.04 | 16.6 | 130.6 |
| 024 Ultra, first prompts, resumed | 37 | 5 | 1 | 35.75 | 47.26 | 15.8 | 54.8 |
| 024 Ultra, revised, stopped | 24 | 3 | 16 | 42.46 | 33.02 | 23.7 | 191.4 |
| **024 Super, revised** | **36** | **7** | **0** | **62.82** | **59.22** | **23.3** | **121.9** |

Use Super for new installations. It completed the sample after one session
interruption and a resume from 37 saved decisions. All six remaining IDs
completed, with no terminal API errors. This is one run. It is slower
than 023 Ultra, and it abstained on five of 38 unanimously answerable
questions, compared with four for 023 Ultra and 15 for the archived run.
All 36 answers included evidence. Of those, 33 hit a reference paragraph.

Against 023 Ultra, answer F1 rose 19.17 points and evidence F1 rose 6.56.
A paired bootstrap over the 12 papers gave approximate 95% intervals of
[6.39, 32.07] and [−3.79, 16.42] respectively. The evidence improvement
remains uncertain. These intervals cannot account for tuning on this set.

The diagnostic used a session deadline. Replaying the elapsed times against
the 300 s web limit gives 36 answers, five abstentions and two likely
timeouts. Both slow questions ended in abstention on answerable questions
(`31b9337f` at 335.1 s and `8cbe3fa4` at 448.8 s). Scoring both as missing
leaves both F1 values unchanged. We estimated this from timings without
replaying all 43 questions in the web UI.

## Changes and failure analysis

The first live Ultra pass had 36 answers, five abstentions and two errors
(35.56 answer F1, 47.26 evidence F1). Resuming missing IDs recovered one
answer. Routing all calls to NVIDIA initially regressed both metrics against
the previous Ultra diagnostic. We added examples of short answer spans,
explicit numeric totals and binary answers, distinguished unsupported
claims from supported negatives, and focused review on the missing claim.
The agent tracks newly observed passages across actions, so a changing
search string alone no longer counts as progress. After three actions
without new text, it attempts synthesis and a separate support check.
Transport retries respect bounded provider delays.

Four consecutive Ultra requests timed out after 220 seconds each. We
stopped that worker after more than 15 minutes without a saved decision.
Of the 16 missing results, two ended in rate limits, five in timeouts,
one was interrupted and eight were never started. On the 27 completed
IDs, the old Ultra run scored 43.13 / 49.22 and the revised run scored
67.63 / 52.59. This subset is biased toward completed calls.

On `1e11e744`, Super reported the requested total 269 while revised Ultra
gave the two counts separately. On `726c5c1b`, Super received no initial
hits for a question about baselines and abstained after further attempts.
On `dde29d9e`, its binary answer matched the reference but its cited
paragraphs did not. A citation ID check alone cannot verify the inference.

## Separate table diagnostic

The main run uses text. We selected three questions whose reference
evidence was confined to tables. A vision request to Nemotron 3.5 Super
produced transcriptions of the public table images. We checked the relevant
labels and numbers against the images. The input contained no reference
answers. The diagnostic included the checked text with the corresponding
caption, preserving the float evidence label.

Super abstained on all three with text alone. With table text added,

* On `818c85ee`, Super cited the source and listed all eight categories in
  20.3 s. Ultra did the same in 37.5 s after abstaining in 234.8 s on text.
* On `fcdbaa08`, Super returned 54.82 in 30.4 s and Ultra returned the
  same overall F1 in 61.6 s. Some references also expect component scores.
* On `31b9337f`, Super cited the table but omitted YELP13. The question
  asks for five tasks while the table includes both SST variants and six
  result columns. The reviewer accepted the incomplete list. Ultra timed out.

These hand-selected checks are excluded from the headline scores. They
do not establish automatic table extraction in the application. The next
quality check should use new papers with readable and image-only tables,
numeric questions, and enough genuinely unanswerable questions to measure
false claims. Review should reconcile a requested count with all relevant
columns and flag inconsistent premises.

See [quickstart](quickstart.md) for reproduction, configuration, data
transfer and cost limitations. Keep raw answers and keys outside Git.
