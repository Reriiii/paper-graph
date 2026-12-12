# Test fixtures

- [`scholar/`](scholar/README.md) contains checked-in arXiv, OpenAlex, and Crossref responses for offline tests.
- `pdf/` holds a small checked-in encrypted sample. `cargo xtask fixtures` writes synthetic PDFs to the git-ignored `pdf/generated/` directory.

## Transformer grounding

[`grounding/transformers/`](grounding/transformers/) contains four original Markdown notes on
attention, position encodings, BERT pretraining, and layer normalization and residual connections.
[`cases.toml`](grounding/transformers/cases.toml) contains 14 questions with verbatim citation
anchors and four refusal cases, including a question about YaRN that the notes cannot answer.
The attention and position notes share a near-identical sentence about repeated tokens. The
source-specific question names the position note in its text because the fixture schema has no
scope field. Run the offline integrity test with `cargo test -p notebook --test grounding_fixtures`.
