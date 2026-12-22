# Verification

Run `cargo xtask fixtures`, `cargo test --locked -p notebook --test grounding`, `cargo xtask check` and `cargo leptos build`. Use the repository .codex/bin first in PATH. Use playwright-cli with an isolated copy of the public 039 workspace and the three PDFs from holdout.md. Keep all documents and responses in ignored data/.
