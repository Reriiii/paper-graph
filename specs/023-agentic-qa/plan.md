# Agentic QA implementation plan

## Diagnosis and decision

[022 measurements](../022-bounded-reasoning/results.md) found zero changed
answers on replay and 94 of 96 acceptances surviving unrelated replacement
text. Marker syntax cannot establish support. Moving that judgment to a
second model request is an experiment. Correlated model errors remain a risk.

## Contract and state

- Expose an opt-in AskService path for a fresh, explicitly scoped question.
  Reuse topic authorization, hybrid seed retrieval, budget checks, usage
  accounting, answer events, source snapshot and transactional commit.
- Materialize the selected ready texts via ordered_body before reading model
  actions. Fall back to scoped hits for oversized papers and flag incomplete
  coverage. Partition text into addressable literal excerpts within the
  existing 300-character citation size. Keep stable IDs across searches.
- The reader selects literal grep, open by ID, an arithmetic expression, a concise claim
  with one or more excerpt IDs, or abstention. Search advances through matches.
  Only in-memory values are available. Calculations use checked integer
  arithmetic over operands present in cited excerpts. No dynamic executable.
- A fresh reviewer request gets the question, proposal, cited data and visible
  context, with no reader conversation. It may approve or identify missing
  evidence for another iteration, including for abstentions. The reviewer
  can also explicitly choose insufficient evidence. Allow a separate
  provider. Expose stage and timing to operators without prompt data.
- Model calls must fit their own context. Keep cited excerpts pinned.
  Terminate on approval, cancellation, caller deadline, resource errors or a
  repeated state with no progress. Distinguish failure from abstention.
- This path targets text. Image and table-specific handling, follow-ups,
  production rollout and model selection remain separate experiments.

## Checks and complexity

Rust only, existing crates, no schema migration, native exceptions or added
dependencies. Offline fixtures cover scope, malicious source instructions,
review feedback, calculation, failure and cancellation. Run the quality gate
on Colab CPU. Exercise a GPU model on public inputs and report errors and
timing separately from answer quality. Retain baseline for paired evaluation.
