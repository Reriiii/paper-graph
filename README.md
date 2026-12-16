# Paper Graph

Paper Graph is a local research notebook for papers. Organize PDFs into topics, search their text, ask follow-up questions grounded in your sources, and open citations in a highlighted PDF preview.

[Release notes and known limitations](CHANGELOG.md) · [Document QA evaluation](specs/018-ocr-throughput/full-benchmark.md)

![Paper Graph workspace with Sources on the left, Chat in the center, and Tools on the right](docs/workspace-overview.png)

## Run locally

Install Rust with [rustup](https://rustup.rs/). The repository pins the toolchain and WebAssembly target in [rust-toolchain.toml](rust-toolchain.toml). Windows builds require Visual Studio Build Tools with the **Desktop development with C++** workload.

```powershell
git clone https://github.com/Reriiii/paper-graph.git
cd paper-graph
cargo install cargo-leptos --locked
cargo leptos watch
```

Open [localhost:7878](http://127.0.0.1:7878), create a topic, and add a paper.

## Research workflow

- **Sources** accepts PDF uploads and DOI or arXiv imports. Attach a PDF to a metadata-only entry to make its text searchable. For an encrypted paper, choose **Add unlocked PDF** and supply an unlocked copy.
- **Chat** supports follow-ups over all ready papers or a selected subset. Click an inline citation to read the passage beside the claim or open its highlighted PDF. The active conversation, draft, and model choice return when you refresh or revisit the topic in the same tab.
- **Tools** opens Search, Graph, and Notes. Find passages by keyword or semantic similarity, explore paper relationships, or save an answer, summary, overview, or comparison. Graph circles grow with the number of papers in the current view that cite them.

On desktop, use the panel icons to hide or show Sources and Tools. Drag either divider to resize it, or focus it and use the arrow keys. Double-click to restore the default width. On a phone, use the pane buttons above Chat.

## Architecture

![Paper Graph architecture showing the research notebook, local web server, PDF ingestion and extraction, passage retrieval, citation graph, SQLite storage, and external services](docs/architecture-overview.png)

The diagram captures revision `9aa7e02`. Download the HTML and open it in a browser to explore the data flows and source evidence. [Interactive Archify report](docs/architecture.html)

| Component | Responsibility |
| --- | --- |
| [Web](crates/web) | Axum serves the loopback app and its API. Leptos renders the pages and hydrates the interface through WebAssembly. |
| [Ingest](crates/ingest), [Extract](crates/extract), and [Scholar](crates/scholar) | A durable job queue drives PDF extraction in a child process, scholarly metadata lookup, passage chunking, optional embeddings, and graph refresh. |
| [Search](crates/search) and [Notebook](crates/notebook) | FTS5 keyword search works locally. Hybrid retrieval combines keyword and vector results when embeddings are available. Chat retrieves within the selected scope, streams an answer, and validates its citations before saving. |
| [Graph](crates/graph) | Matches bibliography entries to papers in the topic and derives similarity links from available vectors. Rebuilds preserve manual links and user overrides. |
| [Store](crates/store) | SQLite holds papers, passages, embeddings, the FTS5 index, ingestion jobs, graph data, conversations, notes, citations, and usage. |
| [LLM](crates/llm) | Connects to local llama.cpp or OpenAI for generation and embeddings. It also provides paid usage accounting in OpenAI mode. |

## Configuration and local data

PDF reading, keyword search, and the existing graph work without an OpenAI key. To run Chat with local Qwen, follow the [llama.cpp setup and provider switching guide](specs/005-local-qwen-provider/quickstart.md). For cloud or scholarly services, copy [`.env.example`](.env.example) to `.env` in the directory where you start the app, or set the variables in your environment. Environment variables take precedence.

| Variable | Purpose |
| --- | --- |
| `OPENAI_API_KEY` | Chat, generated analyses, semantic search, and new similarity links in OpenAI mode |
| `OPENALEX_API_KEY` | Optional scholarly metadata, reference lookup, and open-access PDF discovery |
| `PAPER_GRAPH_DATA_DIR` | Override the local workspace path |

On Windows the default data directory is `%APPDATA%\paper-graph\`. It holds `paper-graph.db`, `paper-graph.toml`, original PDFs, and extracted text. The binary's `--data-dir <path>` flag overrides the environment variable.

In OpenAI mode, OpenAI receives the text needed for enabled model operations. With llama.cpp, generation stays on the local machine. The [local vector retrieval guide](specs/006-local-vector-retrieval/quickstart.md) explains how to enable hybrid search with Qwen embeddings. DOI and arXiv imports contact scholarly services and download available PDFs from their resolved hosts. Use **Settings** to check model availability and review usage and the monthly spending limit.

## Document QA benchmark

[MMLongBench-Doc](https://github.com/mayubo2333/MMLongBench-Doc) is Paper Graph’s primary benchmark for optimizing document QA. The reference snapshot is upstream revision `d73f0dc0be7e0a2ff6a403d5fe65fcd96461f384`, with 1,082 questions across 135 PDFs. Use the full snapshot for headline Accuracy and F1, and keep every question in the denominator when a PDF cannot be processed.

For development comparisons, report document coverage, evidence-page retrieval, and answer accuracy by evidence type alongside the headline scores. Label matched subsets and tests that supply annotated evidence pages as diagnostics. QASPER and ScholarQABench are secondary benchmarks for single-paper text QA and cross-paper synthesis.

For scanned documents, the [OCR setup guide](specs/018-ocr-throughput/quickstart.md) covers the portable `ocr` build and the optional `ocr-ort` CPU build. The [paired Kaggle measurements](specs/018-ocr-throughput/results.md) compare extraction time and evidence integrity on the same pages.

Use the [offline evaluation guide](specs/016-evaluation-reliability/quickstart.md) to prepare both systems' saved predictions with the same versioned export rules before comparing scores. The [replay results](specs/016-evaluation-reliability/results.md) document formatting effects, broken citation references and missing predictions.

## Development

Run `cargo xtask check` for fixture generation, formatting, Clippy, workspace tests, and server and WebAssembly checks. Use `cargo xtask perf` for synthetic search and graph benchmarks.

Development and test builds omit debug symbols and incremental caches to reduce disk usage. `cargo clean --profile dev` clears generated artifacts from `target/debug`. Cargo recompiles them on the next build. To get source line numbers for debugging in a separate cache, run `cargo --config "profile.dev.debug='line-tables-only'" build -p paper-graph --features ocr --target-dir target/debug-symbols`.

- [Configuration reference](specs/001-paper-notebook-graph/contracts/config.md)
- [Notebook validation guide](specs/001-paper-notebook-graph/quickstart.md)
- [Chat workspace validation guide](specs/002-chat-workspace/quickstart.md)
- [Lab Notebook design system](DESIGN.md)
