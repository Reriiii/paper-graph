# Why supported answers are still rare

## Decision

Prioritize evidence extraction and verified operations before changing model routing.
The [14-question text pilot](results.md) and [older full OCR run](../018-ocr-throughput/full-benchmark.md)
measure different builds and modalities. The full run describes historical loss patterns.
It cannot estimate the current build's leaderboard score.

## Reconstructing the losses

Join the archived optimized offline scores and normalized page sets to the public
MMLongBench-Doc sample by zero-based index. There are 1,082 unique scored IDs.
Of the 859 answerable questions, 93 had document failures, 592 received a refusal
and 174 received an answer. Of those answers, 137 earned zero and 37 earned some
credit. Correct refusals on the other 223 questions contributed 197 of 231.55
offline points. A policy that refused every question would get 223 points, assuming
it could emit a refusal even for failed documents.

Restricting to the 766 answerable questions with a completed stream gives this
breakdown. Positive credit includes partial matches under the historical first-line
scorer. The last column compares saved answers for exact equality after the
[additional normalization](../020-answer-reliability/results.md), a separate metric.

| Reference type | Completed | Answered | Positive offline credit | Normalized exact |
|---|---:|---:|---:|---:|
| String | 237 | 87 | 36 | 21 |
| Integer | 285 | 43 | 0 | 7 |
| Float | 99 | 7 | 1 | 2 |
| List | 145 | 37 | 0 | 0 |

Eight numeric predictions with zero original credit exactly match the reference
after normalization. Formatting hides useful answers, yet even normalized extraction
finds only nine exact matches among the 529 numeric and list questions.

Of 592 false refusals, only six had an empty saved page set. There were 401 for
which the retrieved ranges covered every positive annotated page, including 326
with a figure, table or chart label. Page spans combine attempts and may cover
unseen content. A page hit cannot establish whether the model received a usable
cell, row or image. Among questions with full page overlap, 30 of 354 single-page
questions and 3 of 185 multi-page questions earned positive credit. The archived
logs cannot isolate generation from validation failures.

The multi-page subset with complete page coverage includes 151 numeric or list
questions. The old scorer credited none, and the normalized exporter recovered
one exact integer. The remaining 34 questions were strings. This is a useful
stress test for assembling facts across pages, with the caveat that source
coverage is measured at page granularity.

## What the current pilot shows

- All four empty batches (650–653) belong to one guidebook. Read-only inspection
  found 31 page images, 3 image regions and zero searchable text passages. The
  [text retriever](../../crates/search/src/hybrid.rs) excludes original image
  placeholders and the [local runner](../../crates/notebook/examples/mmlong_eval.rs)
  disables image verification. Two of these four questions are unanswerable.
- For 141 the supplied passages contained all three affiliated authors. The draft
  counted two and pointed at a different entry. Names must remain tied to the
  requested section and affiliation, with overlapping rows deduplicated.
- For 494 the same passage contained 42% and 37%. The draft reversed their order
  and cited a different passage for one operand. Subtraction gives five percentage
  points. For 490 the draft proposed 83% and the available 86% used an inclusive
  age boundary. Relaxing validation would allow wrong answers through.
- Both successful answers came from [deterministic checks](../../crates/notebook/src/verified.rs).
  Of eight rejected drafts, five were on answerable questions and three were
  on unanswerable questions. The [retry condition](../../crates/notebook/src/ask.rs)
  handles explicit model refusals but does not generally repair a rejected draft.

## Proposed experiments in order

1. Freeze a development split and an untouched test split by PDF. Keep the same
   model, context budget and scorer. Record per-page searchable text, ranked
   evidence IDs, validation failure category, verified answer and output format
   in public benchmark runs only. Report false refusals and unsupported answers
   alongside answerable scores. Keep document errors separate.
2. Compare normal retrieval with manually verified evidence on the development
   split. Include the complete row, headers, units and periods or the relevant
   image crop. Use labels only for this diagnostic. Measure the change in correct
   drafts and in accepted correct answers separately. If supplying the evidence
   helps, fix extraction and ranking. If drafts stay wrong, focus on reading and
   calculation. If valid drafts are lost, fix the specific verification rule.
3. Route empty text pages to bounded OCR and visual retrieval. Preserve page,
   section and region coordinates. Distinguish unavailable extraction from a
   genuine absence of evidence. Rank individual cells or regions when possible.
4. Ask for typed facts with evidence IDs. Have Rust verify operands and units,
   calculate differences and counts, and deduplicate lists. Allow one targeted
   retry on recoverable errors with new evidence. Keep ambiguous cases unresolved.
5. Compare a stronger reader on identical evidence only after measuring the above.
   Promote changes on unseen PDFs only if answerable performance improves without
   more unsupported answers. Report latency, token use and page-level evidence hits.

## Regression cases for the next change

| Case | What to preserve | Negative control |
|---|---|---|
| 141 | Use the author section, collect all matching affiliations and count distinct people | A committee member elsewhere with the same affiliation must not change the count |
| 494 | Bind each rate to its metric and period, cite the matching passage, then subtract in question order | Swapping the requested operands must reverse the sign. A change of period invalidates the calculation |
| 490 | Distinguish a strict cutoff from an inclusive one | An identical percentage for a different population must fail |
| 650–653 | Detect that no text was extracted and attempt relevant page reading | Preserve refusals on the two unsupported questions |

Use synthetic documents for the regression suite. Keep these public cases out
of the independent test split. For each supported answer record evidence recall,
draft correctness before filtering, and final answer correctness. Report the
fraction of correct drafts lost in validation and the fraction of unsupported
drafts accepted. A single refusal count cannot distinguish those two failures.
