<div align="center">
  <img src="docs/brand-mark.svg" width="72" height="72" alt="">

# Paper Graph

**Ask questions across research papers and check each answer against the original PDF.**

[![Source release v0.2.0](https://img.shields.io/badge/release-v0.2.0-2563eb?logo=github&logoColor=white)](https://github.com/Reriiii/paper-graph/releases/tag/v0.2.0)
[![NVIDIA Nemotron](https://img.shields.io/badge/NVIDIA-Nemotron-76b900?logo=nvidia&logoColor=white)](#model-setup)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-b45309?logo=rust&logoColor=white)](rust-toolchain.toml)
[![MIT license](https://img.shields.io/badge/license-MIT-0f766e)](LICENSE)

[Run locally](#run-locally) · [Guides](#guides) · [Model setup](#model-setup) · [How it works](#how-it-works) · [Evaluation](#evaluation)

</div>

Paper Graph is a research notebook that runs on your computer. Group papers by topic, explore citation links, and compare results side by side. Select a citation to see the passage and open the original page. Save a verified comparison to your notes.

**New workspaces use NVIDIA Nemotron for AI features.** You can read PDFs, search by keyword, and explore the evidence graph without a key. For local inference, choose [llama.cpp](#other-providers).

![Paper Graph with four papers on the left, suggested research questions in the center and tools on the right](docs/workspace-overview.png)

## Run locally

Install [Rust with rustup](https://rustup.rs/) and Git. On Windows, install Visual Studio Build Tools with **Desktop development with C++**. The [toolchain file](rust-toolchain.toml) pins Rust and the WebAssembly target.

```sh
git clone --branch v0.2.0 https://github.com/Reriiii/paper-graph.git
cd paper-graph
cargo install cargo-leptos --locked
cargo leptos watch
```

1. Open [Paper Graph](http://127.0.0.1:7878), select **New topic**, enter a name, and select **Create topic**.
2. Open the topic and add a PDF under **Sources**. Wait for **Ready**. The default limits are 50 MB and 500 pages per PDF.
3. Open **Tools → Search**, choose **Keyword only**, and search for a phrase from the paper. Select the result to read it in context.

> [!TIP]
> To try the app with a generated three-page PDF, follow the [sample search](docs/first-search.md). To ask questions about your papers, [set up a model](#model-setup).

## Guides

| Goal | Guide |
| --- | --- |
| Try Paper Graph without a model or your own papers | [Find a passage in a sample PDF](docs/first-search.md) |
| Check whether two benchmark scores are comparable | [Compare a result across two papers](docs/compare-papers.md) |
| Find your workspace or look up a setting | [Configuration reference](docs/configuration.md) |
| Fix a failed import, missing result, or unavailable model | [Troubleshoot Paper Graph](docs/troubleshooting.md) |
| Understand why a search hit can lead to a refusal | [How Chat checks evidence](docs/why-chat-declines.md) |

## Model setup

### NVIDIA Nemotron

> [!IMPORTANT]
> The database and PDFs stay on your machine. With NVIDIA enabled and a key present, the server can send extracted text for indexing at startup and during import, including passages from existing papers. Search and chat can send questions and passages. Configure [model prices](docs/configuration.md#nvidia) before relying on spending estimates. The monthly limit cannot cap unpriced usage.

1. Get an API key from [NVIDIA](https://build.nvidia.com/). Set `NVIDIA_API_KEY` in the server environment or in a private `.env` file in the directory where you start Paper Graph. See [the example](.env.example). Never commit the key.
2. **Upgrading from v0.1.0?** Edit the existing `[models]` section in [`paper-graph.toml`](docs/configuration.md#data-directory) to match the settings below. A new installation creates them automatically. Upgrades preserve your saved provider.
3. Restart the server. In **Settings**, check the NVIDIA key status and select **Check saved models**. In **Sources**, select the papers you want Chat to use.

```toml
[models]
provider = "nvidia"
nvidia_model = "super"
```

| Task | Default model |
| --- | --- |
| Index passages and embed queries | Nemotron 3.5 Embed 8B · 512 dimensions |
| Rerank passages from the selected papers | Nemotron 3.5 Rerank 8B |
| Read, answer, and review citations in separate requests | Nemotron 3.5 Super VL 120B |

Try asking **“What test accuracy does each paper report? Cite the dataset split and page for each score.”** Check the cited table headings before comparing the values.

### Other providers

| Goal | Setup |
| --- | --- |
| Run chat locally | Start [Qwen with llama.cpp](specs/005-local-qwen-provider/quickstart.md) on port `8080` and set `provider = "llama_cpp"`. |
| Add semantic search to local chat | Start [Qwen3-Embedding](specs/006-local-vector-retrieval/quickstart.md) and set `local_embedding_port = 8081`. |
| Inspect charts and figures locally | Start [Qwen3-VL](specs/014-visual-verification/quickstart.md) and set `local_vision_port = 8082`. Ask about a specific figure or PDF page. |
| Use OpenAI | Explicitly set `provider = "openai"` and supply `OPENAI_API_KEY`. Read the [data transfer and cost notes](docs/configuration.md#openai). |

Restart the app after you change the configuration. Open **Settings** and select **Check saved models**.

Local Qwen mode keeps inference on your machine. DOI and arXiv imports still contact external services. Scanned pages require [optional OCR](specs/018-ocr-throughput/quickstart.md).

## How it works

The [Rust web app](crates/web) runs on Axum and Leptos. A local [SQLite database](crates/store) keeps the search indexes, graph, conversations and notes together.

```mermaid
flowchart LR
    PDF[Paper] --> Extract[Extract text and optional OCR]
    Extract --> Index[(Passages, FTS5 and optional vectors)]
    Index --> Graph[Topic graph and evidence]
    Ask[Question and selected papers] --> Rank[Rank passages]
    Index --> Rank
    Rank --> Rerank[NVIDIA reranker]
    Rerank --> Reader[Reader]
    Reader --> Review[Review claims and citations]
    Review -->|Missing evidence| Reader
    Review --> Answer[Answer with sources or decline]
```

**At import time**, [ingestion](crates/ingest) runs [PDF extraction](crates/extract) in a child process. It indexes passages with their page locations and optionally computes [embeddings](crates/llm). The [graph](crates/graph) connects papers through references and similarity.

**At question time**, the default NVIDIA flow combines keyword and vector rankings in [hybrid search](crates/search/src/hybrid.rs), then reranks candidates. The [reader](crates/notebook/src/agent.rs) can search within the selected papers, open more excerpts, or calculate a value. A separate request to the same model reviews the draft. Chat can revise the answer or decline when support is missing.

**When browsing**, [Graph → Evidence](specs/009-interactive-evidence-graph/quickstart.md) links datasets, metrics and results to indexed passages without a model call.

<details>
<summary>Architecture diagram and interactive report</summary>

![Paper Graph data flow from the browser through ingestion, retrieval and storage to model providers](docs/architecture-overview.png)

This diagram captures revision `9aa7e02`. Download the [interactive report](docs/architecture.html) and open it in a browser to explore that snapshot.

</details>

## Evaluation

In a [43-question QASPER diagnostic](specs/024-nvidia-grounded-qa/results.md) across 12 papers, the default NVIDIA pipeline answered 36 questions and declined seven. It cited at least one reference paragraph in 33 of the 36 answers.

| Run | Answer F1 | Evidence F1 | Median time |
| --- | ---: | ---: | ---: |
| Earlier local Qwen2.5 7B | 39.64 | 41.29 | 16.8 s |
| Earlier hosted Nemotron 3 Ultra | 43.66 | 52.66 | 9.9 s |
| v0.2.0 Nemotron 3.5 Super | **62.82** | **59.22** | 23.3 s |

The sample informed development. Retrieval, prompts, and serving conditions changed together. Two questions exceeded the web app's five-minute deadline. Tables and figures can still lose context during extraction. [Reproduce the diagnostic](specs/024-nvidia-grounded-qa/quickstart.md#repeating-the-diagnostic).

<details>
<summary>Earlier evaluation on a different dataset</summary>

The [v0.1.0 benchmark report](specs/018-ocr-throughput/full-benchmark.md) covers 1,082 [MMLongBench-Doc](https://github.com/mayubo2333/MMLongBench-Doc) questions across 135 PDFs. The system retrieved at least one annotated page for **643 of 844** answerable questions with page labels, yet declined **592 of 859** answerable questions overall.

Paper Graph scored **21.40% Accuracy** and **6.00% F1** with [offline answer extraction](specs/016-evaluation-reliability/quickstart.md). This step reads only the first answer line and can miss parts of a response. These scores are unsuitable for direct leaderboard comparisons.

</details>

## Development

Start with the [contributor guide](CONTRIBUTING.md) for workspace checks, focused tests and reproducible bug reports.

| Command | Purpose |
| --- | --- |
| `cargo xtask check` | Generate fixtures, check formatting, run Clippy and tests, and check the server and WebAssembly client. |
| `cargo xtask perf` | Measure search and graph performance on synthetic data. |

[Workspace validation](specs/002-chat-workspace/quickstart.md) · [Design system](DESIGN.md) · [Release notes](CHANGELOG.md)
