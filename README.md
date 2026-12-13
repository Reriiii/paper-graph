# paper-graph

paper-graph is a local research notebook for organizing papers by topic. Upload PDFs or import
papers by DOI or arXiv ID. Search their passages by keyword or meaning, ask questions with
citations that open the original passage, explore citation and similarity links, and save
summaries and comparisons as notes.

## Run locally

Install Rust with [rustup](https://rustup.rs/). The repository pins the toolchain and the
`wasm32-unknown-unknown` target in `rust-toolchain.toml`. On Windows, install Visual Studio
Build Tools with the **Desktop development with C++** workload for the MSVC toolchain.

From the repository root, run:

```powershell
cargo install cargo-leptos --locked
cargo leptos watch
```

Open [http://127.0.0.1:7878](http://127.0.0.1:7878). Create a topic and upload a PDF or import
a paper by identifier. A DOI with metadata and no accessible PDF appears as **Metadata only**.
Attach the PDF to enable passage search and analysis for that paper.

## Configuration and data

| Setting | Where to set it | What it enables |
|---|---|---|
| `OPENAI_API_KEY` | Environment or `.env` in the working directory | Cited Q&A, analysis, semantic search, and similarity links |
| `OPENALEX_API_KEY` | Environment or `.env` in the working directory | Optional OpenAlex metadata, reference lookup, and open-access PDF discovery |
| `PAPER_GRAPH_DATA_DIR` | Environment | Override the default local data directory |

The library, PDF viewer, keyword search, and existing graph are usable without an OpenAI key.
Use **Settings → Check models** after configuring OpenAI. The Settings page also shows usage and
estimated cost and lets you change the generation models and monthly budget.

Windows uses `%APPDATA%\paper-graph\` by default. The app creates `paper-graph.toml` in the data
directory on first run. The directory also holds `paper-graph.db`, the
original PDFs in `files/`, and the extracted pages in `extracted/`. The compiled binary accepts
`--data-dir <path>`, which takes precedence over `PAPER_GRAPH_DATA_DIR`. The
[configuration reference](specs/001-paper-notebook-graph/contracts/config.md) lists the remaining settings.

## Privacy

The server listens on `127.0.0.1` and has no login. Papers, indexes, conversations, and notes are
stored in the local data directory. When configured, OpenAI receives text needed for metadata
extraction, embeddings, and model requests, including the passages used to ground a response.
DOI and arXiv imports contact scholarly providers with the identifiers they need to look up the
paper and fetch available PDFs. Keep API keys in the environment or the git-ignored `.env` file.

## Development checks

```powershell
cargo xtask check
cargo xtask perf
```

The check command generates PDF fixtures and runs formatting, lint, and offline tests, including
checks for the server and browser builds. The performance command measures search over 200
synthetic papers and graph layout for 100 and 500 nodes. See the [validation guide](specs/001-paper-notebook-graph/quickstart.md)
for scenarios to exercise in the app.
