# Feature specification — Bounded reasoning for grounded answers

**Branch** 022-bounded-reasoning · 2026-12-18

## User scenarios and testing

### US1 — Trust what is published (P1)

A researcher asks for a summary or overview. Given a draft with invented
citations or missing sections, no client receives the rejected text. On success
the streamed text must equal the saved, validated content.

### US2 — Verify comparisons (P1)

A reader asks for the difference between two rates. Given unambiguous
labelled values for the requested period, return the signed gap in percentage
points and cite both inputs. Reversing the requested order reverses the
difference. Incompatible qualifiers or conflicting observations block it.

### US3 — Recover missing evidence (P1)

When the initial material covers only one operand, look for the other inside
the same selection. Preserve the witness already found. Stop if evidence
does not improve or the shared allowance runs out. Keep supported parts of
ordinary multi-part answers.

### US4 — Distinguish unreadable sources (P2)

When a selected scan has images but no searchable passage, tell the reader
which capability is missing or how to request a supported visual check.
Never claim that the requested fact does not exist.

### US5 — Recover a fully quoted result (P2)

A reader asks about several measurements reported together. If a short answer
copies a unique, labelled multi-value result, return its complete source
sentence with a citation. Reject partial, negated, ambiguous or altered results.

### US6 — Verify a named role (P1)

For a direct question about who holds a role in this document's subject,
require a statement assigning the role to the answer. Mentioning a name,
listing other participants or adding unrelated citations cannot establish it.

## Requirements

- FR1. Revalidate current sources before emitting answer text, including analyses.
- FR2. Represent each supported comparison by ordered requirements and exact witnesses.
- FR3. Use checked arithmetic. Distinguish percentage points from relative growth.
- FR4. Bound recovery across the turn and distinguish missing inputs, invalid
  drafts, conflicts and successful verification in benchmark diagnostics.
- FR5. Preserve topic, paper and citation boundaries and avoid new cloud access.
- FR6. Preserve existing grounded prose, visual checks and count calculations.
  Do not infer an exhaustive answer from a ranked subset.

- FR7. Recover only exact numeric spans with the requested qualifiers and
  evidence markers. Never publish a reconstructed paraphrase.
- FR8. For supported singular role lookups, cite the assignment itself.
  Exclude image placeholders from representative text used by analyses.

## Edge cases and assumptions

Initial arithmetic support targets explicit English comparisons. A period
mismatch, an ambiguous field, a repeated attempt without progress, revoked
evidence and missing extraction must be covered. Unrecognized questions retain
existing readers. The wider migration follows [Decision 001](../../docs/qa-architecture.md).

## Success criteria

- No rejected draft text in streamed analysis events across negative fixtures.
- Both operands traceable on every successful comparison fixture, zero
  unsupported comparisons on conflicting or incompatible fixtures.
- At most one additional search round by default and no widening of source scope.
- Record offline regression results and keep previously inspected examples
  distinct from independent quality evidence.

## Extension — closed sections and resource limits

### US7 — Verify the coverage of a requested set (P1)

A reader asks for the number or titles of numbered chapters. Identify the
complete contents section in one selected source, including the closing
boundary. Deduplicate overlapping passages by their canonical offsets. Refuse
if an ordinal is missing or duplicated, a page is skipped, an endpoint is
unknown, competing sections exist, or the evidence cannot be cited in full.

### US8 — Read a labelled table (P1)

A reader asks for a value, a list, a count, a total or an extremum in a named
table. Require one complete table with stable headers, intact rows, exact
keys and compatible units. Ties, ragged rows and conflicting labels must
never silently lose records. Preserve input witnesses and publish a short
result from the same verified operation as the explanation.

### US9 — Keep the whole request bounded (P1)

The user must get a terminal outcome when a provider hangs. Limit generation
and recovery together. Account for instructions, history, output and evidence
before local generation. Never remove a source after granting its marker to
the model or let a retry widen the allowed selection.

### US10 — Maintain source identity across reading and publication (P1)

A source replacement or scope change during a turn invalidates dependent
answers. Keep visual evidence attached to its source and preserve valid
independent prose and cross-paper answers. No uploading sources to new services.

Acceptance requires offline positive and negative fixtures, replay on
inspected examples, separate generalization checks, and the engineering gates.

### US11 — Read a single scanned page and compare measured results (P1)

When an image-only PDF has exactly one physical page and a configured local
reader, resolve a direct visual question against its original page without
guessing among pages. Keep the OCR guidance for ambiguous requests. For
side-by-side comparisons, withhold measurements whose cited paper lacks
the full statement. Keep independent verified cells and recheck their sources.

### US12 — Keep adjacent instructions distinct (P1)

For an action with a numbered procedure, answer a direct step-count question
only when the requested action and complete sequence can be established.
Do not substitute adjacent instructions or count incidental digits. An
answer-format instruction cannot change which action is being counted.

A standalone request for a count cannot be satisfied by a prose fragment
naming an example after the proposed number has failed validation.

A separately titled action can end at a sibling heading for the same
object. Missing spaces after ordinals must not cause silent undercounts.

### US13 — Concurrent chat page requests (P1)

Concurrent page loads for the same topic on one local server must
finish and include the composer. Check completion independently of
parallel test runtimes.

### US14 — See the actual evidence for a direct answer (P1)

A reader opening a chat citation should see the relevant sentence
even when it occurs late in the cited passage. Preserve the original
words and source marker. Avoid a misleading excerpt for competing facts.
Recover rejected short answers only when the source can support a
complete, attributable statement. Do not infer an exhaustive list or
a new answer from a partially supported draft.
