# T103 Rust quality gate

**Pass** on Windows with Rust 1.100.1 and cargo-leptos 0.3.13 on 2026-12-13.

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed after formatting the implementation. |
| `cargo clippy --workspace --all-targets -- -D warnings` | Passed. |
| `cargo test --workspace` | 397 passed. The 2 ignored benchmarks ran in the performance check. |
| `cargo clippy -p paper-graph --features ssr --all-targets -- -D warnings` | Passed. |
| `cargo test -p paper-graph --features ssr` | 111 passed. This includes the Ask follow-up regression after the browser check exposed the retrieval gap. |
| `cargo clippy -p paper-graph --lib --target wasm32-unknown-unknown --features hydrate -- -D warnings` | Passed. |
| `cargo xtask perf` | Both benchmarks passed. Keyword and hybrid search took 44 and 141 ms over 200 papers and 5,000 passages. Graph layout took 2.9 ms for 100 nodes and 53.8 ms for 500 nodes. |
| `cargo leptos build` | Built the server and the browser bundle. |
| Diff check | Passed `git diff --check`. The staged paths include no local data or credentials. The Rust diff adds no unsafe blocks. |

`cargo xtask check` generated the PDF fixtures and ran the format, lint, and test checks
above. The test suite uses offline fixtures. The [safety review](safety-review.md) records
the source handling and citation checks. The [quickstart results](../quickstart.md#validation-results)
record the six browser scenarios and their verification limits.
