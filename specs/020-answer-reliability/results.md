# Answer reliability verification

## Matched local inference

Compared df8a01d with 05c871f on four deliberately selected MMLongBench-Doc cases.
Each revision indexed the same three public PDFs from scratch. Both used local llama.cpp,
Qwen2.5-7B-Instruct Q4_K_M (8 offloaded layers), Qwen3-Embedding-0.6B Q8_0 on CPU,
8192-token contexts and the native text path without OCR or vision. These cases diagnose
known errors. They cannot estimate a leaderboard change.

| Index | Baseline | Candidate | Interpretation |
|---|---|---|---|
| 137 | Allison Crimmins, incomplete, cited 1–4 and 18–19 | Same name and caveat, cited 18–19 | Correct name. Both missed annotated page 14 in citations. It ranked eighth in the new first batch. |
| 138 | Declined | Declined, draft rejected | Correct refusal. Draft named Terry instead of Lebron Brennan and also had malformed formatting. |
| 490 | Yes, cited 5–10 | Declined, draft rejected | Both missed the reference 86%. The new draft contained 86% and a missing-information clause. |
| 651 | Declined | Declined, no evidence | Correct refusal. |

Both revisions returned one correct name and two justified refusals. The candidate
replaced one wrong answer with a false abstention. Both retrieved the annotated page
on 2/2 answerable questions. Citation overlap fell from 1/2 to 0/2 because the old
incorrect binary answer cited a range that included page 7. The candidate's first
text batch had exact single-page hits on 0/2 at rank one and 1/2 at ranks three and five.

For 490 the question asks about users under 35. The passage includes age 35.
That distinction matters for grounded answers. The validator rejected an incomplete
draft, and this run does not demonstrate that it can reason about inequality boundaries.

## Frozen output checks

Reprocessed 1,082 saved Kaggle OCR predictions from paper-graph-mmlong-ocr-optimized
outputs-v1. The original statuses were 191 answered, 789 not found, 93 failed and
9 processing. Among the 191 answers, the original first-line extraction matched 21
references exactly. The additional multipart-v1 field matched 30, gaining indices
96, 157, 161, 315, 420, 436, 531, 537 and 647 with zero lost matches.
These counts measure extraction from unchanged predictions. No inference was run
on that full set and no official ANLS, accuracy or F1 improvement is claimed.

All 80 final answer texts from the frozen QASPER validation replay (20 questions
across four providers) were unchanged. This replay cannot test generation with a new prompt.

## Reproduction and limits

- Build each revision separately with `cargo build --locked -p notebook --example mmlong_eval`.
  Put `[137,138,490,651]` in cases.json. With local embedding and generation servers
  listening on 18421 and 18420, run
  `cargo run --locked -p notebook --example mmlong_eval -- local cases.json FRESH_DIR 18421 18420 qwen2.5-7b-instruct-q4-k-m`.
  Use fresh output directories. Benchmark drafts can contain source text. Keep them local.
- Run `cargo run -p notebook --example benchmark_prepare -- mmlong PREDICTIONS.jsonl NEW.jsonl SAMPLES.json`
  to compare the two extraction fields on saved predictions.
- Formatting, workspace Clippy with warnings denied, notebook all-targets and workspace
  grounding tests passed. The full workspace suite passed 486 tests with four ignored.
  The frozen replay was run separately. The answer-scope fixture covers 18 cases.
- Existing indexes retain their old ranges until documents are reprocessed.
  English question heuristics can miss paraphrases or reject valid answers. They do
  not verify multi-hop reasoning. The next evaluation should separate evidence ranking,
  final citation selection and rejection of valid partial answers on a larger held-out set.
  No model routing change or SLM-MUX integration was made.
