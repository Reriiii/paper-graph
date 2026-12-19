# Working on Paper Graph

Use the [local setup](README.md#run-locally) to run the app. To check PDF indexing, [find a passage in a sample PDF](docs/first-search.md). You can run the default tests without API keys or a model server.

## Find the relevant code

| Area | Start here |
| --- | --- |
| Browser UI, HTTP server and settings | [web](crates/web) |
| Shared types and SQLite storage | [domain](crates/domain), [store](crates/store) |
| Metadata, PDF extraction and background jobs | [scholar](crates/scholar), [extract](crates/extract), [ingest](crates/ingest) |
| Passage ranking, model providers and citation checks | [search](crates/search), [llm](crates/llm), [notebook](crates/notebook) |
| Paper relationships and the evidence view | [graph](crates/graph), [evidence guide](specs/009-interactive-evidence-graph/quickstart.md) |

## Test a change

From the repository root, generate the PDFs once before running individual tests. The full check regenerates them automatically.

```sh
cargo xtask fixtures
cargo test --locked -p search --test search
cargo test --locked -p notebook --test answer_validation
cargo test --locked -p paper-graph --features ssr --test graph
```

Run `cargo xtask check` before submitting. It checks formatting, Clippy, the workspace tests, the server feature and the WebAssembly client. If memory is limited, set `CARGO_BUILD_JOBS=2` and `RUST_TEST_THREADS=2` in your shell.

Keep implementation and automation in Rust. Follow the [project principles](.specify/memory/constitution.md) and link feature changes to their specification and plan under [specs](specs). Include a regression test for fixes. For retrieval changes, add a small [grounding fixture](fixtures/grounding) with the expected evidence and a case where the assistant should decline.

## Report a problem

Open a [GitHub issue](https://github.com/Reriiii/paper-graph/issues/new) with your OS, commit or release, steps to reproduce, and the expected and actual behavior. For a document question, include the search mode, provider, question and expected page from a public or synthetic example. Distinguish a missing passage from a wrong answer or a refusal.

Keep private PDFs, database files, model weights, API keys and raw conversation logs out of issues and pull requests. For a security problem, use [private vulnerability reporting](https://github.com/Reriiii/paper-graph/security/advisories/new).
