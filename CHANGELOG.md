# Paper Graph releases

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
