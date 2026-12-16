# Verification

Run `cargo test -p notebook grounding` from the workspace root. Check that current source markers resolve and that changes in units, scope or numerical values cause refusal. The optional saved-output replay uses public benchmark snapshots in the ignored data directory and no API keys.
