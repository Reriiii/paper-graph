# Quality checks for the Rust workspace

Reuse `cargo xtask check` for fixtures, formatting, Clippy, tests, SSR and WASM.
Run the same entry point in GitHub Actions with read-only repository access.
Check dependencies and spelling separately so an advisory database outage
does not prevent the workspace tests from running.

Use rustup for editor support and coverage instrumentation. Install standalone
Rust tools for dependency checks, spelling, nextest and coverage. Keep the
standard test runner in the gate for example and documentation tests.
Keep mutation and binary size analysis available on demand.

Both initial Linux jobs timed out in concurrent SSR page tests. Running the
library and notes binaries serially passed 100 consecutive runs each locally.
Use one test thread for the server pass and bound the test client's GET
requests, including body collection. Use Tokio's test-only virtual clock to
exercise a stalled route without adding ten seconds to the suite.

The initial Clippy scan reported 254 indexing or slicing warnings in the
workspace and 130 in the SSR pass, with overlapping targets. Review these
per crate. Enforce the other six lints, with test-only allowances for panic
paths and fixture setup. The license policy covers the current dependency
graph and limits the MPL-2.0 exception to option-ext 0.2.0.

## Constitution check and complexity tracking

Before and after design, principles I–V apply. CI invokes existing Rust tooling.
No new application dependency, native exception, unsafe code, provider call,
user data, retrieval change or database migration is required. Use the lockfile
for dependency checks and exercise the tool versions locally.
