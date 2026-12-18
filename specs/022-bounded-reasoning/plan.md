# Implementation plan — Bounded reasoning

Branch 022-bounded-reasoning. See [spec](spec.md) and [Decision 001](../../docs/qa-architecture.md).

## Summary

Keep AskService as the sole coordinator. Move all publication behind the store
transaction. Add an ordered comparison plan, literal evidence readers,
checked fixed-point execution and a scoped fallback lookup. Reuse existing
prose, visual and multipart readers with a common recovery allowance.
Report image-only input separately from an unsupported claim.

## Technical context and structure

Stable Rust 2024 in crates/notebook and crates/search with existing SQLite
storage. No added crates, migrations, external inference defaults or new APIs
on the wire. Use existing title, marker and page snapshots. Preserve ten
sources and the 192 KiB evidence ceiling. No full-document model prompts.

## Constitution check

Before research and after design, I–V pass. All logic stays in Rust. Claims
require live citations. Bound untrusted input and parameterize scoped queries.
Use offline fixtures, stub inference and negative controls. Keep the current
dependency direction, with private reasoning types in notebook.

## Result spans

In crates/notebook/src/validate/quantity.rs allow a literal multi-value
fragment as a selection hint. Verify its unique enclosing sentence with
the existing citation, boundary and question scope checks. Compare all
80 archived responses to the pre-change replay. The previous constitution
assessment applies with the same Rust and fixture boundaries.

## Direct role checks and representative passages

In validate/scope.rs recognize simple English "who is/was the role" questions
with optional "of/in/for this subject". Check literal label or copula
assignments against the bounded batch, reject competing names and require
each citation to show the relation. Preserve its actual source excerpt.
In analysis_passages skip empty and image-only fallback rows. Use existing
offline fixtures and rerun the inspected public examples as diagnostics.

## Validation

Run the failure cases before each fix, then the notebook and workspace
suites and SSR/WASM checks. Record the sampled evaluation separately.
Roll out experimental comparison inference only after checking both signed
results and refusal controls. Record limits of any measurements.

## Complexity tracking

No native exceptions or additional services.

## Extension plan

Before research, the extension satisfies I–V with the existing Rust crates,
storage, provider interfaces and offline test harness. Post-design review
retains those boundaries and adds no native dependency or new service.

1. Search reads ordered ready body passages for one authorized paper in one
   SQLite statement. Cap the scan separately from prompt and citation limits.
   A truncated scan cannot prove coverage. Rebuild only contiguous canonical
   ranges with matching overlap. Never pass the reconstructed document to a model.
2. In notebook use a shared closed-section reader for ordered contents and
   labelled tables. Require both boundaries, verify every member and trace the
   proof to original snippets. Keep deterministic results and source markers
   separate until rendering. Include the checked value in benchmark diagnostics
   only when the answer commits. Preserve unrelated question paths.
3. Bound the turn in AskService. Apply local provider context limits before
   generation and keep stable source numbering through recovery. Distinguish
   resource exhaustion from missing evidence.
4. Recheck original source identities transactionally. Test stale and mixed
   sources. Evaluate held-out documents separately from inspected queries.

For US11, route an implicit visual location only on a confirmed one-page scan.
Reuse the existing two observations, original image worker and publication
checks. Apply the generation deadline, prompt check and source identities to
the structured comparison reader. Require complete literal statements for
numeric cells. No new external calls or storage changes. I–V still pass.

US12 uses the ordered scan from US7. Match an exact action heading, read the
numbered sequence across continuous source blocks, require a distinct closing
boundary and cite both heading and steps. Retain the existing verifier for
standalone titled procedures. Refuse incomplete step-count queries before
model prose. Exercise missing, duplicated and conflicting records. No new
services or dependencies, I–V still pass.

For direct single-part count requests, require numeric evidence to survive
validation before publishing prose. Exercise this on the answer-scope fixture.

Extend US12 for headings on their own line. Recognize gerund requests
and sibling headings with an identical object. Check every ordinal,
including adjacent punctuation, and cite a literal excerpt for each.
Refuse malformed steps, gaps and unknown boundaries. No new dependencies.

For US13 send concurrent GETs through one guarded in-process router
on a shared multithread Tokio runtime. Bound the offline check, verify all
response bodies and repeat the test in isolation and with the chat suite.
Keep model and storage dependencies unchanged.

The parallel chat suite reproduced stalls while independent Tokio runtimes
rendered pages in one process. Isolate page rendering between those test
apps with a test-only async lock. Include router construction by other tests
in the shared side of the lock. Keep concurrency within a single app
and all stream-only tests. Repeat both modes. Do not change server locking.

For US14 measure direct answer grounding on public QASPER text. Use
the existing Kaggle benchmark adapter with the public inputs. Freeze
the unmodified service at 48d2576, select 48 papers from sorted document
IDs starting at offset 30, and keep all questions. Use the first 12
papers for diagnostics and the rest for evaluation. The model receives
only the question and retrieved sources. Use reference annotations only
for offline scoring. Track changes to answers, coverage and exact quote
support on identical model drafts, including negative controls. Reuse
the Rust validator, stored passage IDs and the 300-character quote
contract. Avoid more calls, external services in the app, new crates,
migrations and inference settings. Principles I–V still apply.

For the paired diagnostic, count questions where a displayed citation
contains at least one complete annotated extractive span with four or
more letters. Normalize case and punctuation and match whole tokens.
Count one hit at most per question. Include refusals in the denominator.
Replay single-draft direct questions and require an exact match to the
original answer, source markers and excerpts at baseline. Report excluded
records and inspect changes in either direction. Resample by paper
(10,000 draws) for the 95% interval on the paired difference. This tests
visible evidence, separate from answer correctness. A nonpositive lower bound
or any newly unsupported answer blocks promotion.
