# Verification

Run cargo xtask check from the workspace. Build the application with the
repository cargo-leptos. Use a separate loopback data directory for the
six public pilot prompts. Pin the pilot models and limit each turn to 150 s.
Inspect completed text, flags, persisted citation highlights and errors.
