# Chat model selection and activity

## Technical context
Branch 032 builds on 031. Use Rust, Axum, Leptos, the existing typed answer stream and SQLite. No new services or dependencies.

## Constitution check before research
I–V pass. Rust only, verified evidence stays authoritative, treat all model IDs as untrusted, use synthetic offline fixtures and keep changes inside existing modules.

## Design
Share NVIDIA choices in domain. Apply the allowlisted choice to a request-local settings copy. Record bounded elapsed stage events using a monotonic server clock. Save the trace in the existing message transaction. Render a native disclosure for live and persisted turns and keep legacy answers readable. Do not expose model reasoning, raw searches, prompts or secrets.

## Constitution check after design
I–V pass. The trace contains typed metadata only. Existing citation checks and the final snapshot transaction remain in force. Use cargo xtask check and headless Playwright. No complexity exceptions.
