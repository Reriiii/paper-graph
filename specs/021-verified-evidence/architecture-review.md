# Evidence for the QA architecture decision

Reviewed against repository revision `345c003`. This is a retrospective design study.
We ran the current Rust exporter and validator on saved outputs. We did not retrain,
regenerate model responses, submit a leaderboard run or test the proposed architecture.

## Could selecting between our two existing outputs solve the problem?

Pair the [archived native-text and optimized OCR plus vision runs](../018-ocr-throughput/full-benchmark.md)
by zero-based question index. Both cover the same 1,082 public MMLongBench-Doc IDs.
Only 973 have a completed answer or refusal in both, including 760 answerable
questions on 125 PDFs. The latter cohort isolates response behavior from differing
document failures. The [earlier loss breakdown](failure-analysis.md) used 766
answerable questions completed by the optimized configuration alone.

For each answerable question, take the higher of the two archived offline scores.
This deliberately impossible selector has access to the reference after inference.
It estimates the ceiling of selecting either saved response under this scoring rule.
It says nothing about generating new answers, combining inputs or merging facts.

| On the same 760 answerable questions | Native | OCR + vision | Best saved output per question |
|---|---:|---:|---:|
| Mean historical offline score, including partial credit | 3.80% | 4.55% | 5.09% |
| Normalized exact strings out of 237 | 16 | 21 | 22 |
| Normalized exact integers out of 279 | 2 | 6 | 6 |
| Normalized exact floats out of 99 | 0 | 2 | 2 |
| Normalized exact lists out of 145 | 0 | 0 | 0 |
| Normalized exact total | 18 | 29 | 30 |

- Both refused 572/760. Among the 523 numeric or list questions, both refused
  431. After normalization, every exact native numeric answer was also exact
  in the OCR run. Exact string equality is particularly harsh on lists.
- Historical scores rose on 12 questions and fell on 5. Summing within each
  PDF yielded 8 wins, 4 losses and 113 ties. The mean change was +0.74 percentage
  points, with a descriptive paired PDF-bootstrap 95% interval of −0.29 to +1.91.
  The two runs also differ in build, ingestion and inference setup. These numbers
  do not isolate the effect of OCR.
- Excluding failed documents changes the denominator. Across all 1,082 IDs,
  including unanswerable cases, the same historical scores were 21.25% and
  21.40%. The oracle over those saved scores was 22.52%. These are internal
  diagnostics. The [upstream protocol](https://github.com/mayubo2333/MMLongBench-Doc)
  uses a separate answer extraction step and has revised its annotations.

## Does the same architecture serve papers?

In the archived Kaggle QASPER run, all 1,451 question IDs across 416 papers
matched the local v0.3 reference. Exclude any ID with an unanswerable annotation
to avoid mixed-label ambiguity. Of the remaining 1,208, the app declined 547.
This does not identify which stage caused those refusals.

In a separate six-paper pilot with 20 fixed prompts, 18 had annotated text.
After whitespace normalization 6 contained all annotated paragraphs, 8 contained
some, and 4 contained none. A missing exact paragraph need not mean missing facts.
The current [offline validator replay](../../crates/notebook/src/validate/replay.rs)
checked 80 saved responses across four configurations. The following two examples
show why reader and validator must be evaluated separately.

- On the MCTest margin question (ID prefix `041529e1`), the original Qwen2.5-7B
  short answer scored 1.0 F1. All four values, metric labels and dataset names
  appear together in S4. Replaying the response through the current validator
  returned no answer. The response copied a fragment, while the numeric check
  expects a complete excerpt and simple recovery handles one quantity.
  Preserve the enclosing sentence and bind each value to its label.
- On supervised evaluation tasks, the complete annotated text was present.
  The saved first-pass Answer F1 was 6.90 for Qwen2.5-7B and 86.96 for Qwen3.8-27B
  out of 100. Both responses passed replay. Reader capability still matters.
  These two examples were selected for diagnosis. They cannot rank models.

The [current 14-question pilot](results.md) also contains the opposite failure.
For 494 both rates were in one passage but the reader reversed their order.
For 141 three names were available but only two were counted. Unconditionally
relaxing validation would retain incorrect results. Both pilot successes came
from deterministic code. The four empty batches belong to one image-only PDF.

## Reproduction notes

Use only the public benchmark copies in the ignored local benchmark directory.
Keep inputs, prompts, raw replies and databases out of Git.

1. Under `data/benchmarks/kaggle-suite/`, join `native-offline-scored.jsonl`
   and `optimized-offline-scored.jsonl` in `paper-graph-mmlong-ocr-optimized/outputs-v1/`
   to the official samples. Require unique IDs, check document IDs in the raw exports,
   and select both statuses in `{answered, not_found}` and answer format other than
   `None`. Take the mean of the per-question scores or maxima before rounding.
2. For each arm run `cargo run -p notebook --example benchmark_prepare -- mmlong INPUT FRESH_OUTPUT SAMPLES`.
   Inputs are `mmlong-v2/mmlong-text/predictions.jsonl` and the optimized
   `outputs-v1/predictions.jsonl`. Compare `evaluation.normalized.exact_match`
   on the same IDs, treating abstentions as misses. This diagnostic is separate
   from the historical score. The two methods can disagree on the same output.
3. For uncertainty, group paired answerable score differences by PDF. Draw 125
   PDF groups with replacement 5,000 times, retaining all questions in each draw.
   Divide each sum of differences by its sampled question count. Use the 125th
   and 4,875th sorted values, with System.Random seed 21042 in Windows PowerShell.
4. For QASPER, match `verified-v1/kaggle.jsonl` to `qasper/qasper-test-v0.3.json`
   by question ID. Separately compare `kaggle-qwen38-pilot/prompt-coverage.json`
   and `results/paired-scores.json` with records from
   `cargo test -p notebook --lib frozen_validation_replay -- --ignored --nocapture`.
   Those F1 scores measure the saved first-pass short answer before validation.

| Input | SHA-256 |
|---|---|
| Official samples | `BA7C793F1802CEC7B6B6D86FDAA572FE00C825C9C91429BB2F74BFE235C8A957` |
| Native predictions | `01919407EF965D908E8F778F3D9922497B40E2B126A3EF3390775C3900142D83` |
| Optimized predictions | `5C47D5532275DA17F4872EE0612CC33187531A9D30E05D26CDD1ECD120EF8C72` |
| Native scores | `0B632ECAC877D16FD8C1C24F8B10C46D3F215397C84426F735ECDF89B7FD3B17` |
| Optimized scores | `547459C41535F45BF7E47776C2404E9C5AE3A907B72267DA0D9532776330ADF7` |
