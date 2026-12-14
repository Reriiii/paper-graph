# Paper Graph

Paper Graph is a local research notebook for reading papers and checking claims against their
sources. Organize PDFs into topics, search the extracted text, and open a citation to compare the
claim with the highlighted passage.

## Run locally

Install Rust with [rustup](https://rustup.rs/). The repository pins Rust and the WebAssembly
target in [rust-toolchain.toml](rust-toolchain.toml). On Windows, install Visual Studio Build
Tools with the **Desktop development with C++** workload.

Clone the repository and start the development server. Install `cargo-leptos` once per toolchain.

```powershell
git clone https://github.com/Reriiii/paper-graph.git
cd paper-graph
cargo install cargo-leptos --locked
cargo leptos watch
```

Open [Paper Graph on localhost](http://127.0.0.1:7878), create a topic, and add a PDF.

## Work through a topic

Open a topic to see Sources, Chat, and Tools. Use the panel icons at either end of the Chat
header to hide or show the side panels. Drag a divider or focus it and use the arrow keys
to resize. Double-click the divider to reset its width. This browser remembers your layout.
On a phone, use the pane buttons above Chat.

1. **Sources** accepts PDF uploads and DOI or arXiv imports. A **Metadata only** entry needs a PDF
   before its passages can be searched. For an encrypted PDF, choose **Add unlocked PDF** and
   supply an unlocked copy.
2. **Search** finds passages by keyword or by a combination of keyword and meaning. Filter by
   paper, author, or year. Open a passage and use browser Back to resume the same results.
3. **Chat** streams answers from the topic or selected papers and supports follow-up questions.
   Select a citation number to read its saved passage beside the answer or below it on a phone.
   Use the arrows to check other sources for that reply. **Open PDF** shows the highlighted page
   with an option to switch to extracted text. The active conversation, unsent drafts, and
   model choice for each topic return when you revisit Chat or refresh in the same browser tab.
4. **Tools** opens Search, Graph, and Notes, with direct shortcuts to summarize a paper, compare
   papers, and generate a topic overview. Graph shows paper references and similarity links.
   Notes stores findings for later review.

## Configure model access

Sources, the PDF reader, keyword search, and the existing graph work without an OpenAI key. Chat
keeps the question editable and offers keyword search while answer generation is unavailable.

Set the keys you need in the environment or copy [`.env.example`](.env.example) to `.env`
in the folder where you start Paper Graph. Environment variables take precedence.

| Variable | Purpose |
| --- | --- |
| `OPENAI_API_KEY` | Cited answers, generated analyses, semantic search, and new similarity links |
| `OPENALEX_API_KEY` | Optional scholarly metadata, reference lookup, and open-access PDF discovery |
| `PAPER_GRAPH_DATA_DIR` | Override the workspace location through the environment |

Restart Paper Graph after configuring keys. In **Settings**, use **Check saved models** to
verify availability and review model defaults, estimated usage, and the monthly spending limit.

## Data and network access

Paper Graph listens on `127.0.0.1` and serves one local workspace. On Windows, the default data
directory is `%APPDATA%\paper-graph\`. It contains `paper-graph.db`, `paper-graph.toml`, original PDFs
in `files/`, and extracted text in `extracted/`. The compiled binary accepts
`--data-dir <path>`, which takes precedence over `PAPER_GRAPH_DATA_DIR`.

When OpenAI features are enabled, the app sends the text needed for the requested operation to
OpenAI. DOI and arXiv imports contact scholarly services to look up records and download available
PDFs. Keep `.env` and workspace data out of version control.

## Development

The Cargo workspace uses Rust, Leptos, Axum, and SQLite. To generate test fixtures and run
formatting, Clippy, and offline tests, including checks for the server and WebAssembly client, run
`cargo xtask check`. Run `cargo xtask perf` to measure search and graph layout on synthetic data.

- [Configuration reference](specs/001-paper-notebook-graph/contracts/config.md)
- [Validation guide and offline browser fixture](specs/001-paper-notebook-graph/quickstart.md)
- [Feature specification](specs/001-paper-notebook-graph/spec.md)
- [Lab Notebook design system](DESIGN.md)
