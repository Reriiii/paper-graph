# Bounded QA evaluation · 18 December 2026

## Direct answer citations

Kaggle CPU, Paper Graph Citation Checks v1, reproduced the missing
vocabulary excerpt in `grounding_answer_scope` on `48d2576` with the
new fixtures. After both changes the same test passed. All five Git
blob IDs for the validator and fixtures matched the reviewed checkout.
The run took 18 minutes 14 seconds including the regression check.

| Check | Passed | Failed | Ignored |
|---|---:|---:|---:|
| Workspace tests | 506 | 0 | 4 |
| SSR tests | 143 | 0 | 3 |

Formatting and Clippy with warnings denied passed for the workspace,
with additional Clippy runs for SSR and WASM. The suites overlap.
The fixtures cover late evidence, ambiguous matches, invalid citations
and contradictory quantities.

### Colab replay, 18 December 2026

**Keep the release gate closed.** On the 36 evaluation papers the
estimated change in visible reference spans was +5.88 percentage
points. The paired 95% interval runs from −2.33 to +13.98 points.
The change in supported answer quality remains unproven.

Kaggle v6 fell back to CPU and timed out on model requests. I ran
the [planned sample](plan.md) on a Colab T4 with llama.cpp b13304,
Qwen2.5-7B-Instruct Q4_K_M (8,192 context, temperature 0, seed 22)
and Qwen3-Embedding-0.6B Q8. The Rust adapter used loopback ports
18421 and 18420. It called the benchmark service at `48d2576` with
one paper per question. The first pass saved 164 of 165 records.
Question `1ff0ffeb` returned an invalid response at the 1,024-token
limit. Restarting the model servers and resuming only that question
with the same settings completed the sample. The first 164 records
matched the checkpoint. This retry was external to the application.

| QASPER v0.3 sample | Answers published | Raw Answer F1 | Paragraph Evidence F1 | Visible span before → after | Gains / losses |
|---|---:|---:|---:|---:|---:|
| 12 diagnostic papers | 24/43 | 27.14 | 43.03 | 9/27 → 10/27 | 2 / 1 |
| 36 evaluation papers | 72/122 | 27.75 | 34.75 | 25/85 → 30/85 | 8 / 3 |
| Combined | 96/165 | 27.59 | 36.91 | 34/112 → 40/112 | 10 / 4 |

F1 uses the service export with markers stripped, including explanatory
text, and the best reference per metric. The Rust scorer reproduced
29.46 and 48.04 on the archived 1,451-question run. These papers
were in that prior evaluation. Treat the 36-paper split as a diagnostic
for this revision. The score is for a subset and has no leaderboard rank.

Replaying the stored drafts and passages at `48d2576` reproduced all 165
answers, outcomes and ordered citation markers, passage IDs and quotes.
There were no exclusions for mismatch. At `99c1985` the same 165 answers
and all 228 source links survived. The validator changed 85 excerpts
across 56 questions. Each quote was a literal substring of the cited
passage of at most 300 characters. Numeric recovery changed zero answers.

The visible span check counts questions with a complete reference span
in any displayed quote, including refusals in the eligible denominator.
The interval uses 10,000 document bootstrap draws with seed 22. In
`97708d93` the new quote exposes the metric list. The three evaluation
losses show how matching the draft can hide an important qualification.
In `71413505` a hash table description displaces the single linear scan.
In `7380e62e` an embedding detail displaces the two-layer LSTM architecture.
In `c59d6793` the excerpt loses context about the funny-tweet model.

**Where answers are lost.** In the evaluation split annotators unanimously
marked 102 questions answerable. The service declined 37. Of those,
16 drafts began with a missing-evidence or refusal label and 21 other
drafts failed validation. All five unanimously unanswerable cases were
declined. The remaining 15 had mixed annotations. Among 76 unanimously
answerable questions with eligible extractive spans, 69 had a reference
span somewhere in the retrieved passages. Fourteen declined questions
had a matching span in both the sources and the draft. Review these for
correct attribution and completeness before relaxing any checks. Span
overlap alone cannot show that a claim is supported.

The local Colab notebook, predictions and logs are under the ignored
`data/benchmarks/022-eval/colab/` directory. The SHA-256 of the completed
`predictions.jsonl` is
`19e1bc972c59ad95d2bbba9d7bbcbf473e7fd489819be8f130725e81d97eee84`.

### Validator audit against the pre-022 revision

On Colab CPU I replayed all 165 saved drafts twice per revision through
`AnswerSources::validate_chat`. The baseline was `3ae616b`, before 022,
and the candidate was `99c1985`. Each row had a single draft for a single
question. I held the question, draft, passage IDs and ordering fixed.
This isolates publication rules. It cannot measure effects on retrieval,
generation, or the specialized operations that can bypass generation.

| Input to the validator | Before 022 | Candidate |
|---|---:|---:|
| Published with original passages | 96/165 | 96/165 |
| Published after replacing every passage with unrelated text | 94/165 | 94/165 |
| Published with unchanged answer text after replacement | 92/165 | 92/165 |

With the original sources all 165 outcomes and answer texts matched
across revisions. The control replaced each passage text with “The
pottery kiln was cleaned on a rainy evening.” before rerunning validation,
preserving the marker slots. Of 96 originally published answers, two
were blocked, two lost content and 92 kept identical text. All 69 original
refusals persisted. This measures sensitivity to source content in the
validator alone. It does not estimate the frequency of incorrect answers
in normal use. Source access controls and exact snapshot checks serve
different purposes and should stay in place.

For the 37 declined, unanimously answerable evaluation questions, a
test-only probe applied the production label parser, claim splitter,
citation suffix check, number detector and claim checks to each draft.
The following categories are exclusive, with the numeric rule taking
precedence for drafts that contain multiple failed claims.

| Observed draft pattern | Count |
|---|---:|
| Missing label only | 16 |
| At least one cited numeric claim failed the quote check | 13 |
| Other drafts with a missing trailing marker or unusable marker-only fragment | 8 |

Four of the 13 numeric drafts also had claims missing trailing markers.
In `9489b0e` (CoNLL 2012), `9c529bd` (word2vec) and `065623c` (J48),
the cited passages support the named entities. In `452e2d7` the marker
precedes the claim about pretrained GloVe embeddings. None of the 165
drafts triggered the exact refusal sentinel used for single-question
retrieval recovery. No retry occurred within those saved turns.

The diagnostic question `1e11e744` illustrates a different risk. The
draft cites 106 Freebase templates in S2. S4 adds 163 templates for the
in-house knowledge base. Both references give 269. The numeric quote
check blocked the partial answer without identifying the missing operand.
Simply allowing numeric paraphrases would expose this error.

Prioritize a claim-level test that fails when evidence is removed or
contradicts a claim, alongside positive cases for names containing digits.
Keep a separate check for complete sets and operands. Record validation
failures separately from missing evidence before expanding recovery.

## Extension evaluation

**Decision** Keep the architecture and retain the release gate. The changes
recover several verifiable results. Coverage on new documents is still low.
The paired samples do not establish a positive lower confidence bound.
There was no external judge, leaderboard submission or real vision run.

### Matched replays

The baseline executable includes the role check from `9ecbc84`. The
candidate is `8886864`. Each pair used the same closed native text index,
Qwen2.5-7B-Instruct Q4_K_M, Qwen3-Embedding-0.6B Q8 and an 8,192-token
local context. Each run generated new proposals. I compared the final
answers to the reference meaning and inspected source locations. A partial
answer with a correct requested value counts as a match. A list of examples
in place of a requested count counts as wrong. These criteria differ from
strict string matching. See the original study below for earlier runs.

| Sample | Correct on answerable questions | Wrong published | Missed answerable questions by refusal | Correct refusals on unanswerable |
|---|---:|---:|---:|---:|
| Pilot, 14 questions | 3/9 → 5/9 | 1 → 0 | 5 → 4 | 5/5 → 5/5 |
| Additional PDFs, 12 questions | 1/8 → 2/8 | 1 → 0 | 6 → 6 | 4/4 → 4/4 |
| Procedure check, 5 questions | 2/5 → 1/5 | 1 → 0 | 2 → 4 | — |

- **Pilot** — 137–141, 488–491, 494, 650–653. Both runs retrieved all
  annotated pages on 6/9 answerable cases. Pages 7–8 of one report support
  the new results for 139 and 140, nine chapters and four ordered titles.
  The matched baseline published names for 141 after rejecting its count.
  A previous run declined that question. This variability is why the earlier
  table and the matched replay are reported separately.
- **Additional PDFs** — 82, 153, 187, 227, 329, 403, 454, 471, 596, 667,
  758, 988. Selected by metadata across twelve other documents. The first
  comparison before the procedure fix yielded one correct entity (82) and
  one wrong answer (667) in both versions. The fix recovers 667 with the
  replacement heading and three numbered instructions on page 17. Both
  matched runs retrieved all annotated pages on 5/8 answerable cases.
  The gain is on an inspected example.
- **Procedures** — 96, 401, 476, 894, 904. Both versions verified 96.
  The baseline published an unrelated instruction for 894. It also
  matched the count for 904 with a lone quoted digit. That result was lost
  because the extracted ordinals follow paragraphs and lack a reliable
  closing boundary. The table credits the baseline for that match.

### Follow-up checks

At `ce3c82e` I retested the four affected questions on the saved indexes
without model servers. The new reader recovered 894 from passages 629–630
by recognizing the separate heading and the compact third ordinal. It
returned 4 with both citations. It kept 2 for 96, 3 for 667 and a refusal
for 904. This changes the procedure group to 2/5 correct with three refusals.
The other two questions do not use this parser. This was a targeted rerun,
and the improvement needs to be checked on independent documents.

The 80 archived QASPER responses (20 questions × four readers) had identical
status and text before and after the extension through `8886864`. This
checks the validator on frozen outputs. It does not test fresh generation.

### Remaining failure modes

- Text extraction separated field labels from values in 454. In 988 the
  identity and relation spanned separate passages. The validator could
  not bind them reliably. Layout preservation and cross-passage identity
  are the next areas to measure.
- Counts in prose can still be ambiguous. A numerical token in a verified
  quote is a necessary check for direct count questions, but by itself
  cannot prove that the number describes the requested subject.
- 153, 401 and 403 had image-only evidence. Visual routing and publication
  were tested with offline readers. Accuracy on real images remains unknown.
- All results above are diagnostics on public data with historical runs.
  Neither the repeated pilot nor the corrected examples can establish
  generalization or an improvement on an unseen leaderboard.

### Chat concurrency

The SSR chat suite stalled in a page render. The individual test passed
in isolation. In 12 parallel repetitions of the original ten tests, three
exceeded a seven-second watchdog. A new integration test sends eight
concurrent GETs through one in-process router on a two-worker runtime.
It checks response status and composer markup under a ten-second deadline.
It passed 24 isolated runs (192 requests).

For the eleven-test suite I repeated each configuration 12 times using
a 13-second process watchdog. Each test app has its own Tokio runtime.
The request fan-out inside the new test remains concurrent in both modes.

| Isolation between test apps | One test thread | Twelve test threads |
|---|---:|---:|
| None | 12/12 | 7/12 |
| Separate only the four page-render tests | 12/12 | 10/12 |
| Also exclude construction of unrelated routers during page renders | 12/12 | 12/12 |

At twelve threads the first configuration had four watchdog stops and
one elapsed deadline. The second had two watchdog stops. The last uses
a test-only read/write lock. Stream tests can still run together.
This result narrows the failure to the test setup under these conditions.
It does not identify a dependency-level cause or measure production
throughput. No locks or deadlines were added to the HTTP server for this test.

### Engineering checks for the extension

A private CPU-only Kaggle run of `cargo xtask check` completed in about
16 minutes excluding queueing. It checked `ce3c82e` with the SSR test patch.
The resulting Git blob for `crates/web/tests/ask.rs` was
`2ee375ae9708c6f2da6a2be8b8800bfa042f6e1a`, identical to `67a577f`.
The run used the pinned Rust 1.100.1, three build jobs and one test thread.
No benchmark inputs, local databases or private documents were attached.

- Formatting, all three Clippy targets with warnings denied and fixture
  generation passed. The WASM check covered the hydration library.
- Workspace tests passed 505 with four ignored, including all 19 grounding
  tests. The complete-section fixture exercised 32 cases.
- SSR tests passed 143 with three ignored, including the concurrent render
  and the localhost guard documentation example.

A Windows rerun had hit a linker lock on the scholar test executable.
Another reported a missing ring archive while compiling the guard doctest.
Builds overlapped on the same target directory. The full Kaggle run is the
completed verification. The Windows concurrency repetitions above were
separate. A clean full Windows rerun remains unverified.

## Initial implementation through d3953ca

**Decision** Keep this branch experimental. The pilot gained one supported
answer and the inspected text group lost one wrong answer. The evidence is
too limited to establish a general improvement in answer coverage or deploy this by default.

## Method

Compared the prior 021 pipeline with the first implementation of
[Decision 001](../../docs/qa-architecture.md). Used the Rust MMLongBench-Doc
runner with local Qwen2.5-7B-Instruct Q4_K_M, Qwen3-Embedding-0.6B Q8 and
native extraction. The visual verifier was off. The numeric pilot and first
six-document check used the code at 8cd7970. The later role guard applies
to none of their questions. The two text checks include the role guard
from 9ecbc84. The separate summary change in 50ff017 has no effect on chat.

IDs below are zero-based indices in the public samples. I reviewed the
published meaning, source pages and refusals against the reference. A correct
entity with a partial-answer warning counts as an entity match. A failed PDF
counts as a miss on the full sample. Correct abstentions include explicit
unreadable-source notices on unanswerable items. A page hit alone does not
count as a correct answer. These are manual diagnostics, with no official judge
or leaderboard submission.

| Group | Correct answerable, before → after | Wrong answers published, before → after | Correct abstentions, before → after |
|---|---:|---:|---:|
| Inspected pilot, 14 | 2/9 → 3/9 | 0 → 0 | 5/5 → 5/5 |
| Separate PDFs, 6 | 0/4 → 0/4 | 0 → 0 | 2/2 → 2/2 |
| Inspected text, 5 | 2/5 → 2/5 | 1 → 0 | — |
| Additional text, 6 | 2/6 → 2/6 | 0 → 0 | — |

Across these 31 selected questions the candidate matched 7 of the 24
answerable references. It declined 14 others and failed to open three
encrypted documents. The prior pipeline matched 6, gave one wrong answer,
declined 14 and failed on the same three PDFs. Both abstained on all seven
unanswerable questions. The groups mix development and diagnostic samples.
Their totals describe observed outcomes only.

### What changed

- **Pilot** — 137–141, 488–491, 494, 650–653. The archived 021 run and
  022 replay of a fresh native index both retrieved all annotated pages for
  6/9 answerable questions. The additional supported result was 494. Two
  excerpts on pages 10–11 yielded 42% minus 37%, or 5 percentage points.
  The reference renders this as 5%. The other two answers were 137 and 488,
  including an alternative table for 488. Only two of the three cited all
  reference pages. Four questions had only image placeholders.
- **Separate PDFs** — 33, 256, 590, 831, 941, 1011. Both native runs failed
  to process 1011 and abstained on the other five. This gives 0/3 on completed
  answerable cases. One scan was unreadable, one draft undercounted exhibits
  and another proposed the correct count without establishing the full set.
- **Inspected text** — 132, 232, 383, 434, 703. Both versions used the
  same saved index and retrieved the annotated page for 4/5. Both identified
  the entities in 232 and 383, with partial-answer warnings. The draft for
  132 had the right phone number, but the extracted address lacked a local
  link to the named facility. The text reader could not read 434. Both versions
  in the paired run proposed the same wrong person for 703 with the same
  citation. The new role check rejected that proposal. This group informed
  the fix and cannot measure its generalization.
- **Additional text** — 238, 707, 718, 945, 1028, 1068. After freezing
  the changes, I selected six distinct PDFs outside the small evaluation groups
  using single-page, pure-text string metadata. This public dataset has
  historical full runs, so these are new to this iteration only. In both
  versions, 1028 and 1068 failed native ingestion as encrypted PDFs.
  I replayed the four readable papers on the same index and checked the two
  failures separately with native ingestion. The standalone failure-only
  run exited with no predictions. Both versions matched 238 and 707, and
  declined 718 and 945. I counted 718 as answerable under the runner's
  annotated-page rule, even though the reference says "N/A". On 707
  both cited the answer-bearing passage. The candidate also cited a
  passage without the literal answer. This remains a citation precision
  risk. The two correct entities out of four completed requests do not
  establish any improvement.

### Archived QASPER validation

Replayed 80 stored outputs from four readers on the same 20 requests through
the before and after validators. One answer changed. For Qwen 7B on
`041529e1…` a previous refusal became a complete cited source sentence
containing both datasets and both metrics. The other 79 status and answer
pairs were unchanged. No new model inference was involved in this comparison.

## Boundaries

The recovery allowance defaults to one distinct retry across the turn.
Setting `retrieval.max_recovery_rounds` to zero disables recovery. A complete
rate proposal still needs a bounded conflict check. Three English forms
support signed differences of labelled rates within a single selected paper.
The role check covers simple English singular roles in short, explicit lines.
It can miss valid paraphrases and cannot establish the identity of every
entity in free prose. Both checks depend on what extraction preserved.

Keep the existing count and growth readers. For the next measured change,
test whether preserving headings and complete rows improves the missed lists,
counts and entity bindings. Use distinct documents and measure supported
answers and false assertions together. Exhaustive scans, general multi-hop
planning, adaptive OCR and a global token/time budget remain outside this
slice. No precision interval, stable latency estimate or claim of a positive
lower confidence bound is justified by these samples.

## Engineering checks at 50ff017

Formatting and workspace Clippy with warnings denied passed. The workspace
suite passed 499 tests with four ignored by default. I ran the archived
validation test separately. All 17 grounding integration tests passed.

During the final `cargo xtask check`, the SSR library test for an empty topic
stalled for over a minute and I stopped that test process. The same executable
passed both individually and across 12 repeated runs of the three library tests.
The full SSR rerun passed 142 tests with three ignored. SSR and WASM Clippy
passed. The cause of the one stall remains unresolved.

## Reproduction

Use [the offline checks](quickstart.md). With the local benchmark archives
installed, run `cargo test --workspace --lib frozen_validation_replay -- --ignored --nocapture`
at each revision and compare by ID and model. For public PDF checks build
`cargo build --workspace --example mmlong_eval`. Supply each index list as
a JSON array, start the two loopback model servers and use separate output
directories. For a paired text check, pass the first run's closed index to
the other executable.

```text
mmlong_eval local cohort.json run-a 18421 18420 qwen2.5-7b-instruct-q4-k-m
mmlong_eval local-replay cohort.json run-b 18421 18420 qwen2.5-7b-instruct-q4-k-m run-a/run.sqlite
```

The public PDFs, model files, indexes, prompts and generated answers stay
outside version control.
