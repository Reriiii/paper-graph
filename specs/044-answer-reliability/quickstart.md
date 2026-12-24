# Verification

Run `cargo xtask fixtures`, `cargo test --locked -p notebook --test grounding`, `cargo xtask check` and `cargo leptos build` at repository root. Use the pinned local tools on Windows. Follow evaluation.md with a separate data directory in Playwright CLI. Inspect answer, Activity, each selected paper and citation highlight.

## Offline cases

- `cargo test -p notebook --test grounding review_keeps_split_evidence` checks binary answers in English and Vietnamese, split numeric grids, reviewer IDs and saved citation boundaries.
- `cargo test -p notebook --lib review_compares` checks peer expansion for two sources with the same caption number. The incomplete answer must be declined.
- `cargo test -p notebook --lib scoped_means` rejects duplicate chart labels, inconsistent legends and incomplete sets.
- `cargo test -p notebook --test grounding explicit_metric` checks the named column, signed values, conflicting units and ambiguous rows.
- `cargo test -p notebook --test grounding each_paper_requires` checks paired tables and figures in English and Vietnamese with no model calls.

## Live replay

Upload the four public PDFs from evaluation.md in order. Wait for Ready.
Pin NVIDIA Nemotron 3.5 Super with automatic embedding and reranking and
10 passages. Concatenate each original question and its answer_format with
a space. Send each once with one paper selected and no previous conversation.
Time the response stream through completion. Compare the saved answer without
citations to the dataset evaluator's gold field. Check each citation against
its paper and passage highlight, normalizing whitespace. Keep all private
credentials, source files and raw outputs outside Git.
