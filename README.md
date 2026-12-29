<div align="center">
  <img src="docs/brand-mark.svg" width="72" height="72" alt="">

# Paper Graph

**Ask questions across research papers and check each answer against the original PDF.**

[![Release v0.6.0](https://img.shields.io/badge/release-v0.6.0-2563eb?logo=github&logoColor=white)](https://github.com/Reriiii/paper-graph/releases/tag/v0.6.0)
[![NVIDIA Nemotron](https://img.shields.io/badge/NVIDIA-Nemotron-76b900?logo=nvidia&logoColor=white)](#model-setup)
[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-b45309?logo=rust&logoColor=white)](rust-toolchain.toml)
[![MIT license](https://img.shields.io/badge/license-MIT-0f766e)](LICENSE)

[Core diagram](#core-architecture) · [Run locally](#run-locally) · [Guides](#guides) · [Model setup](#model-setup) · [Evaluation](#evaluation)

</div>

Paper Graph is a research notebook that runs on your computer. Group papers by topic, explore citation links, and compare results side by side. Select a citation to see the passage and open the original page. Save a verified comparison to your notes.

**New workspaces use NVIDIA Nemotron for AI features.** You can read PDFs, search by keyword, and explore the evidence graph without a key. For local inference, choose [llama.cpp](#other-providers).

## Core architecture

[![Paper Graph indexes PDF text, tables and charts in SQLite. Chat checks selected papers locally, verifies images when enabled or retrieves passages for review. It checks citations and source revisions before saving.](docs/paper-graph-core.svg)](docs/paper-graph-core.svg)

*Interactive NVIDIA chat in v0.5.0 · [Full-size SVG](docs/paper-graph-core.svg) · [Model routing](docs/configuration.md#retrieval-in-chat) · [Detailed flow](docs/qa-architecture.md#interactive-chat-in-v050)*

Dashed lines indicate optional paths. [Table ranking](specs/043-verify-table-comparisons/results.vi.md) · [CSQA gain](specs/047-evidence-accuracy/quickstart.md) · [Brand icons](https://github.com/simple-icons/simple-icons)

## Run locally

### Windows x64 portable build

[Download the v0.6.0 Windows ZIP](https://github.com/Reriiii/paper-graph/releases/download/v0.6.0/PaperGraph-v0.6.0-windows-x64.zip) · [SHA-256 checksums](https://github.com/Reriiii/paper-graph/releases/download/v0.6.0/SHA256SUMS.txt) · [What changed](CHANGELOG.md#v060--2026-12-29)

If you have a portable folder, extract it completely, open `paper-graph.exe` and go to [Paper Graph](http://127.0.0.1:7878). Keep the console open. Press Ctrl+C to stop. The app stores papers and settings in its [data directory](docs/configuration.md#data-directory). The package includes the OCR runtime. [OCR weights](specs/018-ocr-throughput/quickstart.md) are optional and installed separately.

To build the folder from source, follow the prerequisites below. Extract the [verified Windows ONNX Runtime 1.27.0 archive](specs/018-ocr-throughput/quickstart.md) into `target/` so it contains `onnxruntime-win-x64-1.27.0/lib`. With the repository tools on Windows, run

```powershell
$env:PATH = "$PWD\.codex\bin;$env:PATH"
cargo xtask package target/PaperGraph
```

Choose a new destination for each build. Keep private `.env` files and data outside any folder you distribute.

For an [offline first answer](specs/045-product-readiness/quickstart.md#first-answer-without-credentials), check the individual paper in Sources. With just one ready paper, **All sources** also checks for supported local answers before choosing a model.

### Development

Install [Rust with rustup](https://rustup.rs/) and Git. On Windows, install Visual Studio Build Tools with **Desktop development with C++**. The [toolchain file](rust-toolchain.toml) pins Rust and the WebAssembly target.

```sh
git clone --branch v0.6.0 https://github.com/Reriiii/paper-graph.git
cd paper-graph
cargo install cargo-leptos --locked
cargo leptos watch
```

**Upgrading an existing installation?** Stop the server and back up the entire [data directory](docs/configuration.md#data-directory) before startup. Schema 6 migrates named vector indexes. Review [provider routing and costs](docs/configuration.md#retrieval-in-chat) before using Auto.

1. Open [Paper Graph](http://127.0.0.1:7878), select **New topic**, enter a name, and select **Create topic**.
2. Open the topic and add a PDF under **Sources**. Wait for **Ready**. The default limits are 50 MB and 500 pages per PDF.
3. Open **Tools → Search**, choose **Keyword only**, and search for a phrase from the paper. Select the result to read it in context.

> [!TIP]
> To try the app with a generated three-page PDF, follow the [sample search](docs/first-search.md). To ask questions about your papers, [set up a model](#model-setup).

![Paper Graph with four papers on the left, suggested research questions in the center and tools on the right](docs/workspace-overview.png)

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

Hosted chat starts on **Auto**. NVIDIA has priority, followed by other configured providers of open models and then a connected Kaggle server. Auto may send questions and evidence to another provider. Open the reader button or [Retrieval in Chat](docs/configuration.md#retrieval-in-chat) to see live status, pin individual roles, choose a passage limit, or inspect local OCR for future PDF imports. **Activity** shows the models selected for each reply.

With [free-only mode](docs/configuration.md#free-only-mode), Auto stays on NVIDIA. Confirm your accounts have no paid billing first. Choose a different **Reviewer** such as Groq or Google Gemini to read the evidence independently before checking each draft. That provider receives your question and passages.

To prefer [Cloudflare BGE-M3 and Cohere Rerank](docs/configuration.md#cloudflare-bge-m3-and-cohere-rerank) in Auto, enable the workspace option outside free-only mode. This sends existing passages to Cloudflare when indexing starts. Cohere can receive candidate passages even if Auto falls back to keywords. Pin models in chat to require a particular pair.

Try asking **“What test accuracy does each paper report? Cite the dataset split and page for each score.”** Check the cited table headings before comparing the values. Expand the citation count to open a passage by paper and page. During generation, **Activity** shows elapsed time since sending. A saved reply shows the time from each stage to the next event, including network and queue time.

If a model fails, inspect the last stage and your draft. **Try again** sends the question once with your current settings. You can also edit the question or switch readers. If the connection drops, check for the saved reply first.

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

1. **Index papers.** [Ingestion](crates/ingest) runs the [PDF parser](crates/extract) in a child process. [SQLite](crates/store) stores passages, page locations, and [embeddings](crates/llm). The [topic graph](crates/graph) shows citations, shared references, and similarity between papers.
2. **Check the selected papers.** Chat can answer supported table comparisons and chart questions directly from indexed evidence. It checks competing values and can decline ambiguous comparisons. An optional visual verifier reads the selected image twice. [Check where images are sent](docs/configuration.md) before enabling it.
3. **Retrieve evidence when needed.** Auto looks for an available embedding model with an index covering all selected sources. It uses keyword search if none qualifies. [Hybrid search](crates/search/src/hybrid.rs) combines BM25 and cosine similarity with reciprocal rank fusion. An optional reranker scores up to 24 candidates. For ordinary multi-paper chat, high-ranking semantic matches keep places in the candidate pool and alternate with the ranked results. Chat settings let you choose 5, 10 or 20 passages.
4. **Check the answer.** In interactive NVIDIA chat, the [reader](crates/notebook/src/agent.rs) proposes a claim with citations and the reviewer checks its evidence. They share one opportunity to find missing evidence or correct the answer. Chat checks the source revision before saving. Expand **Activity** for timings and open a citation to inspect its page.

The [Rust web app](crates/web) runs on Axum and Leptos. You can also browse [Graph → Evidence](specs/009-interactive-evidence-graph/quickstart.md) to trace datasets, metrics, and results to indexed passages without a model call.

<details>
<summary>Historical architecture snapshot and interactive report</summary>

![Paper Graph data flow from the browser through ingestion, retrieval and storage to model providers](docs/architecture-overview.png)

This diagram captures revision `9aa7e02`. Download the [interactive report](docs/architecture.html) and open it in a browser to explore that snapshot.

</details>

## Evaluation

Use [baseline-qa-01](docs/stability-baseline.vi.md) to compare changes to retrieval, citations and free-provider routing. It records the tested revision, repeatable checks and rules for promoting a new baseline. The small live sample measures known regressions only.

For QASPER dev runs, see the [NVIDIA-only and keyword options](specs/054-free-provider-routing/quickstart.md) or the [diagnostic CLI guide](specs/052-evidence-diagnostics/quickstart.md) for Cloudflare and Cohere retrieval, optional figure and table verification and offline comparisons.

The [v0.5.0 evaluation](specs/048-adaptive-retrieval/results.vi.md) used 36 new QASPER dev papers in six libraries. With BGE-M3 and Cohere, 84 of 103 questions had a matching passage in the top ten. The first reader prompt retained evidence for 79. Keeping Cohere’s order also reached 79. See the [per-run measurements](specs/048-adaptive-retrieval/metrics.csv).

For 18 answerable questions asked twice, manual review accepted 11/18 replies with the target paper selected and 8/18 across six papers. Seven of 44 live attempts, including eight abstention checks, reached the 140-second client limit. These are internal diagnostics. The sample used text from QASPER and did not test PDF extraction or OCR.

The [v0.4.0 regression report](specs/043-verify-table-comparisons/results.vi.md) covers 12 known AirQA cases. Eight local answers matched all 37 cited passages to highlights. Four questions lacked evidence and were declined. Two additional hosted questions took 74 and 134 seconds. These checks measure regression coverage on selected cases and cannot predict accuracy on unseen papers.

The [v0.3.0 verification report](specs/036-improve-grounded-answers/results.md) covers scoped search, chat and OCR on a small sample. One of three live chat requests hit the 150-second test deadline.

In an earlier [43-question QASPER diagnostic](specs/024-nvidia-grounded-qa/results.md) across 12 papers, the v0.2.0 NVIDIA pipeline answered 36 questions and declined seven. It cited at least one reference paragraph in 33 of the 36 answers.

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
