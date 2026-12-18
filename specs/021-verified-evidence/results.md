# Verified evidence results

## Matched local inference

We used the same 14 public MMLongBench-Doc questions across three PDFs for each
run. The sample includes the four earlier diagnostics plus ten related questions.
These examples informed implementation. Treat the results as development checks.
No full leaderboard submission or independent generalization test was performed.

| Metric | ff2dccd baseline | 3bb5262 ranking | 6e9edc0 single-passage checks | beb4bad final |
|---|---:|---:|---:|---:|
| Correct short answers out of 9 answerable | 1 | 1 | 1 | 2 |
| Correct refusals out of 5 unanswerable | 5 | 5 | 5 | 5 |
| False refusals out of 9 | 8 | 8 | 8 | 7 |
| Single-page hit at rank 1 out of 9 | 0 | 2 | 2 | 2 |
| Single-page hit within top 3 out of 9 | 2 | 4 | 4 | 4 |
| Any retrieved page overlaps annotation out of 9 | 6 | 6 | 6 | 6 |
| Any cited page overlaps annotation out of 9 | 0 | 1 | 1 | 1 |

Short answers use the text before the first citation. We checked each against the
reference. No unsupported answer was published on the five unanswerable cases.
All runs used native text only, with fresh indexes, Qwen2.5-7B-Instruct Q4_K_M,
Qwen3-Embedding-0.6B Q8_0 and 8192-token contexts. The final two answers came
from deterministic verification. There was no model upgrade or additional generation.

## Attribution

- **137**. The assignment on page 14 moved from eighth to first. Ranking alone
  still yielded additional citations and an incomplete notice. The verifier returned
  Allison Crimmins with the assignment on page 14 as its sole citation.
- **488**. Reranking moved the row from fourth to first. The initial verifier
  could not see its header. The final verifier matched overlapping text between
  the preceding header and the row, checked the quarter labels, and confirmed
  (1,104 − 807) / 807 × 100 ≈ 37%. The table on pages 25–26 supports the answer.
  The annotated chart is on page 5, so this counts as a citation miss.
  The same measure for the unsupported periods in 489 was refused.
- **490**. The new draft proposed 83% without a valid supporting quotation.
  The passage reports 86% for ages 35 and below. The question asks for under 35.
  Refusal remains a benchmark miss. No inclusive boundary was silently converted.
- **650–653**. No evidence reached the model on these four questions. Two are
  answerable. Reranking cannot repair missing candidates. The other four missed
  answerable questions involve chapter counts, a contents list, author affiliation
  counting and comparing two rates.
- The validator now preserves supported quantities with a leading source ID
  or one missing-information line. Fixtures check those repairs and reject
  wrong groups, units, cutoffs, extra values and unresolved markers. We saw
  no separate increase in correct answers attributable to this change in the pilot.

## Verification and reproduction

Use the local runner described in [the earlier protocol](../020-answer-reliability/results.md)
with the following cases.json and a fresh directory for each revision.

```json
[137,138,139,140,141,488,489,490,491,494,650,651,652,653]
```

Formatting, workspace Clippy with warnings denied and all 490 active workspace
tests passed. Four tests were ignored by default. The frozen QASPER validation
test was run separately. All 80 saved responses produced identical output records
before and after. Replay checks validation only.

The ranker is restricted to single-paper, single-part batches. The direct checks
cover a limited set of English role questions and positive integer rows with
three quarterly columns and a year-over-year change. Role labels are a proxy
for responsibility and may be ambiguous in a document covering several projects.
The checks do not establish arbitrary multi-step conclusions. The next test should
measure unseen documents, specifically candidate recall, table layouts and
false refusals, before inferring a wider gain.
