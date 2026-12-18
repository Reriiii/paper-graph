# Hosted model diagnostic, 18 December 2026

For a stability trial, start with NVIDIA Nemotron 3 Ultra. Keep agentic QA
opt-in. Ultra returned a decision on every question and cited at least one
reference paragraph on 35 of its 37 answers. Its improvement in answer
overlap remains uncertain. Use a fresh set of documents before promotion.

## What ran

A local Rust harness based on `5182dcf` exercised `AskService::run_agentic`
with a temporary JSON Schema adapter. Only public QASPER v0.3 test data
went to the two inference providers. The runs used no OpenAI inference or embeddings.
The harness and raw outputs remain local. The app gained no provider or
default configuration change.

* Same 43 question IDs and 12 papers as the [Colab diagnostic](results.md),
  sorted paper IDs at offsets 30 through 41. This sample informed development.
* For each question, replay the ten ranked texts from the 022 Colab retrieval
  trace. All 430 mapped to local text. The reader could still search and open
  other excerpts in the selected paper. The harness supplied no reference
  answers to the models. This isolates generation from a new embedding run.
  The original 023 prompts and their ordering could differ.
* The two roles used separate requests to the same model. The direct control
  ran the existing synthesis prompt once on the initial excerpts, retaining
  citation ID validation. It skipped tools and model review. This changes
  prompt, search, and review together.
* Temperature zero, strict structured output requested. NVIDIA had up to
  8,192 output tokens per call and Groq 4,096. The older Qwen2.5-7B Q4_K_M
  run used 1,024. Different serving stacks, context limits and output budgets
  confound comparisons with the archived run.
* Use the original best-reference token and paragraph F1 metrics on a
  0–100 scale. An abstention predicts Unanswerable and no paragraphs.
  A failed or interrupted question scores zero on both metrics. Latencies
  are seconds for completed decisions, including abstentions and retries.
  The five questions outside the 38 unanimously answerable cases include
  four with conflicting references and one unanimously unanswerable case.
  This sample gives little information about unsafe over-answering.

## Results on all 43 questions

| Model and mode | Answers | Abstentions | Errors | Abstentions on 38 | Answer F1 | Evidence F1 | Median | p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Qwen2.5-7B agent, archived | 26 | 17 | 0 | 15 | 39.64 | 41.29 | 16.8 | 60.0 |
| Nemotron 3 Ultra agent | 37 | 6 | 0 | 4 | 43.66 | 52.66 | 9.9 | 27.2 |
| Nemotron 3 Ultra direct | 35 | 8 | 0 | 6 | 33.42 | 50.45 | 3.8 | 7.0 |
| Qwen4 direct | 38 | 5 | 0 | 3 | 28.34 | 47.28 | 3.0 | 8.7 |
| Qwen4 agent | 39 | 3 | 1 | 1 | 54.62 | 52.04 | 16.6 | 130.6 |

The NVIDIA model IDs were `nvidia/nemotron-3-ultra-550b-a55b`
and `qwen/qwen4-35b-a3b`. We manually stopped Qwen4 on `818c85ee`
after 63 completed calls including 62 grep actions and resumed on the
remaining questions. The interrupted case was unanimously answerable.
That leaves 36 of 38 answered by Qwen4, 34 by Ultra and 23 by the archive.
Across all questions, 33 of Qwen4's 39 answers and 21 of the archive's
26 shared a paragraph with a reference. The p95 uses nearest rank and
excludes the interrupted case, so it understates the operational risk.

| Paired change in points | Answer F1 (95% interval) | Evidence F1 (95% interval) |
| --- | ---: | ---: |
| Ultra vs archive | +4.01 (−11.01 to +20.27) | +11.37 (+3.63 to +19.20) |
| Qwen4 vs archive | +14.98 (+2.86 to +25.76) | +10.75 (−1.57 to +22.54) |
| Qwen4 vs Ultra | +10.97 (+1.02 to +19.87) | −0.62 (−8.42 to +6.61) |
| Ultra agent vs direct | +10.23 (+1.97 to +20.20) | +2.21 (−3.24 to +6.93) |
| Qwen4 agent vs direct | +26.28 (+18.82 to +32.54) | +4.76 (−2.26 to +11.45) |

Intervals use 10,000 paired bootstrap draws by paper, seed 23, as in
the archived analysis. They describe variation within this reused sample.
Single runs across 12 papers cannot establish production reliability
or predict leaderboard scores. Differences use the underlying scores
before rounding.

## What the traces show

* Ultra made 153 calls, including 30 ordinary reviews that all approved
  the proposal. Of 13 fallback syntheses, seven passed the final support
  and citation check. Six ended in abstention. These traces cannot tell
  whether the reviewer rejected the draft or the draft lacked citations.
  Of 11 newly answered questions, nine shared a reference paragraph and
  three achieved full answer F1.
* Qwen4 made 221 successful calls including the interrupted search. The
  ordinary reviewer issued 39 approvals, ten requests for revision and
  one abstention. Two fallback checks ended in abstention. On `8cbe3fa4`
  it challenged a “fully supervised” claim citing a baseline. The final
  answer changed from yes to no, matching the reference polarity after
  167 seconds. On `1e11e744` Qwen4 gave both counts and the total of 269,
  Ultra gave both counts, and the archived answer gave only 163.
* Ultra used 461,591 input and 61,275 output tokens across returned calls,
  Qwen4 used 653,310 and 92,678. Direct generation used 122,300 and 23,877
  for Ultra, 118,275 and 9,405 for Qwen4. Usage excludes unreturned calls.
  The agent improved answer overlap in these comparisons. Its responses
  were also shorter on average. The direct control cannot identify how
  much of the change came from the reviewer alone.

## Other endpoints

Both trials stopped early after ten decisions each. We stopped them
manually because of repeated service failures and long search loops.
The subsets differ and are biased toward questions that completed.

| Endpoint | Started | Completed | Service errors | Interrupted | Median completed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Groq `qwen/qwen3.8-27b` | 19 | 10 | 8 | 1 | 51.7 s |
| NVIDIA `moonshotai/kimi-k3.1-pro` | 13 | 10 | 0 | 3 | 127.4 s |

* Groq returned 65 HTTP 429 responses and eight HTTP 400 JSON generation
  failures, seven on review and one on final support. Classifying those as
  refusals would misdiagnose the model. On the ten completed questions,
  Answer / Evidence F1 was 71.78 / 60.67 versus 43.91 / 52.45 for the
  archived agent and 74.46 / 51.11 for Qwen4. Including all 19 attempts
  gives 37.78 / 31.93 versus 44.65 / 45.56 for the archived agent.
* Kimi saw 64 HTTP 429 and 28 HTTP 503 responses across three concurrent
  question groups. Concurrency may have aggravated throttling. One
  completed question took 850.5 seconds. On the ten completed questions
  Kimi scored 59.42 / 40.25 versus 41.77 / 42.60 for the archived agent
  and 65.38 / 41.42 for Qwen4. Counting all 13 starts gives 45.70 / 30.96
  versus 35.68 / 40.46 for the archived agent.
* HTTP counts include retries. Manual interruption measures the outcome of
  this trial. It does not establish that the model could never finish.

## What to fix first

1. Record whether tables and figures are present in the searchable input.
   Seven questions have a reference citing a table or figure. On three,
   every reference cites one. In `818c85ee`, both references point to Table 3.
   The indexed prose contains `TABREF11` without those cells. The tool
   loop remembers twelve searches and detects an exact repeat of state.
   Trying new search strings can therefore continue without new evidence.
   Track new excerpt IDs and route persistent lack of progress to the
   existing synthesis and support check. Test that pagination still works.
2. Keep the reason for every unsuccessful answer. Separate missing data,
   an unsupported draft, a draft with no citations, an invalid provider
   response, and an interrupted search. In `fcdbaa08`, Qwen4's reviewer
   correctly distinguished a 7.44% relative gain from an absolute F-score.
   The agent spent 130.6 seconds before abstaining.
3. Evaluate reviewer decisions against saved drafts with the same evidence
   and a human check of support. Require an unseen sample with unanswerable
   questions and table content before changing defaults. Long correct
   explanations can lose overlap against a one-word answer, and a matching
   paragraph alone cannot verify every claim.

Local files under `data/benchmarks/023-eval/providers/` include
`comparison.csv` with one row per question and configuration, per-run
JSONL predictions, and stage logs. Unattempted rows carry blank scores.
