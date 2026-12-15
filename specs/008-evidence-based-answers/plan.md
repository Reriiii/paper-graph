# Implementation plan for evidence-based answers

## Technical context and constitution check

Use the existing Rust notebook, search, and store crates with the same SQLite database and provider traits. No dependencies, schema migrations, or provider requests are added. Treat model drafts and source text as data. Validate drafts inside the existing size and retry budgets. Recheck citation scope and current passages at persistence before publishing.

## Design

1. Ask for a short cited direct answer, followed by individually cited claims and an explicit missing-evidence marker. Use the existing Markdown and citation format. Buffer Chat drafts, apply claim-level citation coverage and keep supported units when another unit fails.
2. Reuse complete quotation verification for numeric findings across Chat. For explicitly requested count differences over unambiguous labelled rows, bind the requested metric and dataset or method names to two rows in the same table. Require compatible conditions, parse counts without rounding, compute the difference in Rust, and cite the source rows. Skip calculation when there is ambiguity or insufficient evidence.
3. Use the existing evidence recovery if the complete draft lacks support. Save and stream the same validated content. Keep the analysis commands compatible with their existing structured section headings.
4. Test plain answers, claims mixed with uncited text, exact quotations, partial coverage, durable citations, and the swapped-metric case in an offline fixture. Exercise a small local Qwen check separately with the existing runtime if available.

## Evidence contract

A numerical quotation uses one current citation and a complete sentence or labelled row. Each verified arithmetic result carries the two passages that supply its operands. Claims without usable current citations are withheld. A missing-evidence marker is rendered as a fixed app message, so generated gap text does not introduce unsupported claims.

## Post-design check

This design preserves the Rust-only stack, keeps verification on topic-scoped evidence, adds bounded parsing with no new dependencies, and exercises the normal Chat entry point in offline tests.
