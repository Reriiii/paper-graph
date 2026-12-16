<div align="center">
  <img src="docs/brand-mark.svg" width="72" height="72" alt="">

# Paper Graph

**Compare research papers and trace each finding back to the page it came from.**

[v0.1.0 source release](https://github.com/Reriiii/paper-graph/releases/tag/v0.1.0) · [MIT license](LICENSE) · [Rust 1.100.1](rust-toolchain.toml)

[Run locally](#run-locally) · [Try a comparison](#try-a-comparison) · [Model setup](#model-setup) · [How it works](#how-it-works) · [Evaluation](#evaluation)

</div>

![Paper Graph with four papers on the left, suggested research questions in the center and tools on the right](docs/workspace-overview.png)

Paper Graph is a local research notebook for PDFs. Group papers by topic, explore their citation graph and ask questions across selected papers. Open a citation to read the original passage beside the answer.

## Run locally

Install [Rust with rustup](https://rustup.rs/) and Git. On Windows, install Visual Studio Build Tools with **Desktop development with C++**. The [toolchain file](rust-toolchain.toml) pins Rust and the WebAssembly target.

```sh
git clone https://github.com/Reriiii/paper-graph.git
cd paper-graph
cargo install cargo-leptos --locked
cargo leptos watch
```

Open [127.0.0.1:7878](http://127.0.0.1:7878), choose **New topic** and upload two PDFs under **Sources**. Once indexing finishes, open **Tools → Search** and look for a term both papers use. The default limits are 50 MiB and 500 pages per PDF.

> [!TIP]
> You can read PDFs, search by keyword and explore indexed evidence without an API key. For chat, choose a [model provider](#model-setup).

<details>
<summary>Try search with a sample PDF</summary>

With the app running, open a second terminal in the repository and run `cargo xtask fixtures`. This generates [synthetic test files](fixtures/pdf/README.md), including a file over 50 MiB for testing upload limits.

1. Upload `fixtures/pdf/generated/valid-3pages.pdf` and wait for **Ready**.
2. In **Tools → Search**, choose **Keyword only** and search for `BETA`.
3. Open the result and look for **PAGE TWO BETA** on the second page.

</details>

## Try a comparison

Suppose two papers report different scores on the same benchmark. Are they measuring the same thing?

1. Open **Graph → Evidence** and search for the benchmark or metric.
2. Under **Cross-paper results**, check each paper’s method, unit and test conditions. If no comparison appears, open the matching passages directly.
3. With chat enabled, select the papers in **Sources** and try this prompt.

   > Which results use the same dataset, split and metric? Give the value and page for each paper. Flag any missing conditions that prevent a fair comparison.

4. Check each citation in the PDF before saving the comparison to **Notes**.

## Model setup

Paper Graph creates `paper-graph.toml` on first launch. Edit its `[models]` section, restart the app and open **Settings → Check saved models**.

| Goal | Setup |
| --- | --- |
| Run chat locally | Start [Qwen with llama.cpp](specs/005-local-qwen-provider/quickstart.md) on port `8080` and set `provider = "llama_cpp"`. |
| Add semantic search to local chat | Start [Qwen3-Embedding](specs/006-local-vector-retrieval/quickstart.md) and set `local_embedding_port = 8081`. |
| Inspect charts and figures locally | Start [Qwen3-VL](specs/014-visual-verification/quickstart.md) and set `local_vision_port = 8082`. Ask about a specific figure or PDF page. |
| Use OpenAI | Keep the default `provider = "openai"` and supply `OPENAI_API_KEY` through the environment or a local `.env` file. See [`.env.example`](.env.example). |

> [!IMPORTANT]
> OpenAI mode sends text to OpenAI for enabled model operations and can incur charges. Review usage and the monthly spending limit in **Settings**. Local Qwen mode skips OpenAI calls.

### Files and imports

- On Windows, `%APPDATA%\paper-graph\` holds the configuration, SQLite database, PDFs and extracted text. Set `PAPER_GRAPH_DATA_DIR` to use another directory. The server’s `--data-dir` flag takes precedence.
- DOI and arXiv imports contact external services. `OPENALEX_API_KEY` is optional. If an entry says **Metadata only**, attach a PDF to make its contents searchable. For encrypted files, choose **Add unlocked PDF**.
- Scanned pages require [optional OCR](specs/018-ocr-throughput/quickstart.md). The default build reads embedded PDF text.

## How it works

The [Rust web app](crates/web) runs on Axum and Leptos. A local [SQLite database](crates/store) keeps the search indexes, graph, conversations and notes together.

```mermaid
flowchart LR
    PDF[Paper] --> Extract[Extract text and optional OCR]
    Extract --> Index[(Passages, FTS5 and optional vectors)]
    Index --> Graph[Topic graph and evidence]
    Ask[Question and selected papers] --> Rank[Rank passages]
    Index --> Rank
    Rank --> Model[Local Qwen or OpenAI]
    Model --> Check[Check citations]
    Check --> Answer[Answer with sources or refusal]
```

**At import time**, [ingestion](crates/ingest) runs [PDF extraction](crates/extract) in a child process. It indexes passages with their page locations and optionally computes [embeddings](crates/llm). The [graph](crates/graph) connects papers through references and similarity.

**At question time**, [hybrid search](crates/search/src/hybrid.rs) combines keyword and vector rankings using reciprocal rank fusion. The [notebook](crates/notebook) checks citations against retrieved passages. A valid citation tells you where to look. Read the passage to decide whether it supports the claim.

**When browsing**, [Graph → Evidence](specs/009-interactive-evidence-graph/quickstart.md) links datasets, metrics and results to indexed passages without a model call.

<details>
<summary>Architecture diagram and interactive report</summary>

![Paper Graph data flow from the browser through ingestion, retrieval and storage to model providers](docs/architecture-overview.png)

This diagram captures revision `9aa7e02`. Download the [interactive report](docs/architecture.html) and open it in a browser to explore that snapshot.

</details>

## Evaluation

The [v0.1.0 benchmark report](specs/018-ocr-throughput/full-benchmark.md) covers 1,082 [MMLongBench-Doc](https://github.com/mayubo2333/MMLongBench-Doc) questions across 135 PDFs. The system retrieved at least one annotated page for **643 of 844** answerable questions with page labels, yet declined **592 of 859** answerable questions overall.

Paper Graph scored **21.40% Accuracy** and **6.00% F1** with [offline answer extraction](specs/016-evaluation-reliability/quickstart.md). This step reads only the first answer line and can miss parts of a response. These scores are unsuitable for direct leaderboard comparisons.

## Development

Start with the [contributor guide](CONTRIBUTING.md) for workspace checks, focused tests and reproducible bug reports.

| Command | Purpose |
| --- | --- |
| `cargo xtask check` | Generate fixtures, check formatting, run Clippy and tests, and check the server and WebAssembly client. |
| `cargo xtask perf` | Measure search and graph performance on synthetic data. |

[Configuration reference](specs/001-paper-notebook-graph/contracts/config.md) · [Workspace validation](specs/002-chat-workspace/quickstart.md) · [Design system](DESIGN.md) · [Release notes](CHANGELOG.md)
