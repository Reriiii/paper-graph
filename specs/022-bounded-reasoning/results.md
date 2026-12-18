# Bounded QA evaluation · 18 December 2026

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
