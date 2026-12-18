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
and contradictory quantities. These checks do not estimate the change
in answer accuracy or citation quality on new papers. Keep the release
gate closed pending the paired evaluation in the [plan](plan.md).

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
