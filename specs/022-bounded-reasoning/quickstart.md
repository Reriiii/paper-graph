# Validation

Use the private Kaggle CPU notebook `Paper Graph Bounded QA Checks`
for the full build on a resource-constrained workstation. Version 2
pins `67a577f` and prints elapsed time, active stage and progress every
15 seconds during long Cargo stages. It also writes `quality.log`.
Version 1 produced the results in [the report](results.md). Version 2
was saved without repeating the full build. Its progress helper was
tested separately with a simulated stall and error. The notebook uses
the public repository and generated fixtures only.

For an offline workstation with the Rust dependencies cached, run
`cargo xtask fixtures`, then `cargo test -p notebook --test analysis`
and `cargo test -p notebook grounding`. Check zero leaked drafts, signed
rate gaps with two exact anchored citations, refusal on ambiguity, and
explicit feedback for unreadable scans. Run `cargo xtask check` from the
workspace root. No model server or API key is required for these checks.

Run `cargo test -p paper-graph --features ssr --test ask` for the web
contract. The test `concurrent_chat_renders_complete_on_one_server`
exercises eight page loads on the same router. A single test thread
still exercises concurrent requests inside that test.

## Test a single selected document

Import one of the [fixture sources](../../fixtures/grounding/collections/sources)
as a note, wait for indexing and explicitly select that paper in chat.
The exact operations support a narrow set of English questions. The
[fixture manifest](../../fixtures/grounding/collections/cases.toml) contains
expected values and source excerpts. Examples include

- `How many rows are in Table 3?`
- `How many chapters are in this report?`
- `How many steps are required to replace the cover?`

Open the citations and check the header, entries and closing evidence.
In the last example, verify that the three steps belong to replacement.
Removing the end of the list or introducing a missing step should prevent
publication. To exercise both positive and negative cases offline, run
`cargo test --workspace --test grounding grounding_checks_complete_sections`.
The test uses a deliberately irrelevant model answer.

## Limits

- Select one paper for a complete set. The scan stops at 512 body passages
  or 512 KiB including repeated metadata. The proof must fit the configured
  retrieval limit and at most ten distinct passages. Each cited excerpt
  must be unique within the reconstructed section and fit one passage.
- The contents reader expects a numbered list with printed page numbers
  and a closing section. The table reader supports a named rectangular
  Markdown grid. Repeated labels in a PDF can support a direct cell lookup.
  They cannot prove complete row coverage.
- Numbered actions need a matching heading and 2–24 consecutive steps.
  A new titled list can close a standalone procedure. For an inline
  `To …:` heading the reader requires a closing page reference followed
  by a section heading. A heading on its own line can be closed by a
  different action on the same object. Other layouts may be refused.
- A local visual reader is optional. It can resolve an unambiguous visual
  question on a single scanned page. It cannot replace a complete set
  with a guessed total. Native text checks run without this reader.
- Generation and retrieval share a 300-second deadline. The local text
  reader reserves output space and drops older history before optional
  passages. See [the evaluation](results.md) for coverage and limits.
