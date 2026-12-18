# Validation

Run `cargo xtask fixtures`, then `cargo test -p notebook --test analysis`
and `cargo test -p notebook grounding`. Check zero leaked drafts, signed
rate gaps with two exact anchored citations, refusal on ambiguity, and
explicit feedback for unreadable scans. Run `cargo xtask check` from the
workspace root. No model server or API key is required for these checks.
