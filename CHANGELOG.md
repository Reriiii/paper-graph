# Paper Graph releases

## v0.2.0 — 2026-12-18

Paper Graph now uses NVIDIA Nemotron by default for new workspaces. This source release adds passage reranking, a reader that can look up more evidence, and a separate review of each draft.

### Getting started and upgrading

Follow the [build instructions](README.md#run-locally). You can explore a [sample PDF](docs/first-search.md) without credentials. Existing installations keep their saved provider. To switch to NVIDIA, set `provider = "nvidia"` and `nvidia_model = "super"` in the existing `[models]` section, supply `NVIDIA_API_KEY` on the server, and restart.

**Before enabling NVIDIA**, read the [configuration and cost notes](docs/configuration.md#nvidia). Indexing can send text from existing papers to NVIDIA at startup. The spending limit cannot cover unpriced calls. Local inference through llama.cpp remains available.

### What changed

- Nemotron 3.5 Embed 8B indexes passages and embeds questions. Nemotron 3.5 Rerank 8B orders candidates from the selected papers.
- Nemotron 3.5 Super can open excerpts, search for more evidence, and calculate values. A separate request to the same model checks each draft. You can select Ultra in the configuration.
- Chat tracks whether searches uncover new passages. When progress stalls, it tries a final synthesis and support check.
- The [comparison guide](docs/compare-papers.md) shows how to verify dataset splits, reported values, and page citations. The [troubleshooting guide](docs/troubleshooting.md) covers indexing and missing answers.

### Evaluation and limitations

On a [43-question QASPER development sample](specs/024-nvidia-grounded-qa/results.md), Super answered 36 questions and declined seven. Answer F1 was 62.82 and evidence F1 was 59.22. The median time was 23.3 seconds. Two questions took longer than the web app's five-minute deadline. This sample informed development and cannot establish leaderboard performance.

Check original pages for tables and figures. Missing headers or cells can lead to incomplete answers even when the citation is valid.

## v0.1.0 — 2026-12-16

This first source release brings paper import, search, cited answers, notes and an interactive evidence graph into a local research workspace.

### Getting started

Follow the [build instructions](README.md#run-locally) with the pinned Rust toolchain and Cargo.lock. For local chat, configure [Qwen through llama.cpp](specs/005-local-qwen-provider/quickstart.md). Model weights, OCR assets and API keys are supplied separately. OpenAI mode can incur charges and sends the text needed for model operations to OpenAI.

### What you can do

- Organize PDFs by topic, import papers by DOI or arXiv, and attach a PDF to a metadata-only record.
- Search passages with SQLite FTS5 and optionally combine keyword matches with [local vector retrieval](specs/006-local-vector-retrieval/quickstart.md).
- Ask questions about selected papers, follow citations into the PDF and save answers or comparisons to notes.
- Inspect citation and similarity links. Open [Graph → Evidence](specs/009-interactive-evidence-graph/quickstart.md) to check the passages behind reported results and compare their experimental conditions.
- Enable [optional OCR](specs/018-ocr-throughput/quickstart.md) for scanned pages and use the [offline evaluation tools](specs/016-evaluation-reliability/quickstart.md) to compare saved predictions.

### Known limitations

Check cited passages before relying on an answer, especially for tables, figures, numbers and multi-page comparisons. The assistant can miss evidence and decline answerable questions. Encrypted PDFs may require an unlocked copy.

In the [MMLongBench-Doc run](specs/018-ocr-throughput/full-benchmark.md), 126 of 135 PDFs became ready. The assistant declined 592 of 859 answerable questions. Offline scoring gave 21.40% Accuracy and 6.00% F1 across 1,082 questions. The local first-line extractor can discard correct information, so these scores cannot be directly compared with the default GPT-4o extraction protocol.
