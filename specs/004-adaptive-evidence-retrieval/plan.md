# Implementation plan

## Constitution check

Use the existing Rust search, notebook and storage interfaces. Bind query values in SQLite and feed stored text into the existing escaped prompt boundary. Preserve eligibility rules, citation IDs and refusal. Add offline tests and run formatting, Clippy and workspace tests. No new dependencies or schema changes.

## Design

- Search assembles bounded hybrid lists for explicit question clauses, uses reciprocal rank fusion with deterministic term-coverage reranking, and reserves budget for different clauses. Keep the original graph path and preserve focused comparisons.
- For compound questions or recovery, expand from a bounded number of leading hits to adjacent same-section passages in the same paper. Preserve individual offsets, pages and citation IDs. Use one broader lexical query for recovery while retaining the ordinary relevance check.
- Chat orchestrates initial retrieval and at most one recovery round. Hold back the refusal sentinel while streaming and only regenerate when the recovery candidates differ. Emit replacement source previews before the final attempt. Preserve graph and numerical validation.
- Add a Rust benchmark preparation tool that can normalize cited sentence boundaries and explicit Boolean leads from existing JSONL. Store regenerated benchmark artifacts separately from the original run.
- Diagnostics use structured debug events via the existing search tracing dependency. Record counts and phase only.

## Post-design constitution check

The design keeps production traffic topic-local, makes no extra generation call for a successful single-pass answer, and gives each neighbor its own stored citation. No new dependencies, native exceptions, unsafe code, or external services.
