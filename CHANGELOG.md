# Paper Graph releases

## v0.6.2 — 2026-12-30

Paper Graph v0.6.2 improves how Chat checks answers to lists and multi-part questions in a single selected paper.

### Fixes

- Chat looks for detailed lists and descriptions of methods beyond the first matching passages. It can ask the reader to revise a list that cites only examples or omits a name from a short, explicitly counted list.
- When Chat detects two or three separate questions, the reviewer must identify a distinct cited claim for each part. A single passage can support more than one claim. Chat withholds the answer if it cannot verify coverage.
- Chat checks some parenthetical details against the citations for the specific claim. A detail found elsewhere in the paper can prompt a correction. Chat still allows at most two reads.

### Installation and limits

Stop Paper Graph and back up your data directory. Check the Windows x64 ZIP against `SHA256SUMS.txt`, extract it into a new folder and run `paper-graph.exe`. The unsigned package includes ONNX Runtime. API keys and optional OCR weights are separate.

These checks apply to new answers and can still miss important details. In both live trials of the final build on one multi-part question, the answer omitted a method named in the paper. Verify important claims against the source. See the [list evaluation](specs/057-answer-coverage/results.vi.md) and [multi-part evaluation](specs/058-multipart-review/results.vi.md) in Vietnamese.

## v0.6.1 — 2026-12-30

Paper Graph v0.6.1 fixes cases where Chat accepted a claim about the wrong experiment or missed evidence later in a passage. Free-only Chat can keep searching when NVIDIA retrieval services are unavailable.

### Fixes

- Chat checks that the cited text supports the conditions in the question. For standalone yes/no answers, the reviewer reads the question and excerpts without seeing the draft. Chat withholds the answer when it cannot verify the conclusion and quotes.
- When the first reading finds too little evidence, Chat can revisit parts of the selected paper it missed, including text cut off at the end of an excerpt.
- In [free-only mode](docs/configuration.md#free-only-mode), Auto can use **Local sparse vectors** and **Local term ranking** when an index or retrieval service is unavailable. These options use the existing text index and require no model download. Hosted readers and reviewers still receive the question and evidence.
- For a single paper with labelled table rows, Chat can look up a numeric cell by table number, row and column in English or Vietnamese. It declines ambiguous matches. A caption alone cannot supply missing values.
- OpenAI streaming now handles a leading UTF-8 byte order mark, even when split across network chunks. This addresses [RUSTSEC-2026-0733](https://rustsec.org/advisories/RUSTSEC-2026-0733.html) using the [upstream fix](https://github.com/jpopesculian/eventsource-stream/pull/10).

### Installation and limits

Stop Paper Graph, back up your data directory and verify the Windows x64 ZIP against `SHA256SUMS.txt`. Extract the whole archive into a new folder and run `paper-graph.exe`. The unsigned package includes ONNX Runtime. API keys and optional OCR weights are separate.

Saved answers are unchanged. Check important claims in the cited passages. Chat can still omit items from a list or decline an answerable question. The [evaluation report in Vietnamese](specs/056-grounded-retrieval/results.vi.md) and [benchmark instructions](specs/056-grounded-retrieval/quickstart.md) distinguish retrieval tests from end-to-end answer quality.

## v0.6.0 — 2026-12-29

Paper Graph v0.6.0 improves how Chat checks claims against their sources and keeps the QASPER diagnostic running when NVIDIA embeddings are unavailable.

### Fixes

- Chat checks individual claims against the passages they cite. It can withhold an answer when a draft adds an unsupported detail to a near-verbatim quote. Ordinary OpenAI and llama.cpp answers, summaries and topic overviews now receive an additional review before publication. This can increase latency and usage.
- Replying with a paper title resumes the pending question within the selected sources. Comparison answers get an extra check for missing datasets, baselines and evidence linking names to labels.
- The free NVIDIA QASPER diagnostic previously counted questions as processed even when indexing failed before the reader ran. If the embedding service is unavailable, it now keeps the local text, switches to keyword search and skips reranking for the rest of the run. It records the search mode per question. Use `--free-nvidia --keyword` to keep retrieval consistent from the start. [Benchmark instructions](specs/054-free-provider-routing/quickstart.md)

### Provider settings

[Free-only mode](docs/configuration.md#free-only-mode) is opt-in. It keeps Auto on NVIDIA and blocks paid routes such as OpenRouter GPT-OSS. Gemini and GLM Free are available by explicit selection. Choosing a different reviewer in this mode sends it the question and excerpts for a separate reading before it sees the draft. Confirm that your accounts have no paid billing. Paper Graph cannot verify account plans.

### Installation and limits

Stop Paper Graph and back up the data directory. Extract the entire Windows x64 ZIP into a new folder and run `paper-graph.exe`. The unsigned ZIP includes ONNX Runtime. Supply API keys and optional OCR weights separately. Verify the archive against `SHA256SUMS.txt` before extracting.

Previously saved answers are unchanged. Check important claims in the original passages. The [regression checks](docs/stability-baseline.vi.md) cover known cases. The [QASPER recovery tests](specs/054-free-provider-routing/results.vi.md) verified three questions after an outage. A complete 200-question accuracy result is still unavailable.

## v0.5.0 — 2026-12-24

Paper Graph v0.5.0 adds a Windows x64 portable build, improves comparisons across selected papers and shows which models handled a question.

### What changed

- Search indexed text while embeddings are pending. Retry a paused index manually. Chat Activity records model choices and elapsed time.
- Compare aligned table panels and check chart series on a single page. Dataset answers use evidence from the current study. Two-paper comparisons require evidence from both papers.
- Multi-paper retrieval protects strong semantic matches through reranking and shares the first prompt across passages. Chat keeps labelled rows together.
- With `bge_cohere = true`, Auto prefers Cloudflare BGE-M3 and Cohere. Cohere may receive passages even during keyword fallback. Select **Off** to disable reranking.

### What we measured

In a [36-paper QASPER dev diagnostic](specs/048-adaptive-retrieval/results.vi.md), 84 of 103 six-paper searches found matching evidence in the top ten. The first prompt retained evidence for 79. Keeping Cohere’s order also reached 79. Manual review accepted 11 of 18 replies with one paper selected and 8 of 18 across six papers. Seven of 44 live attempts reached the 140-second client limit. These internal results use QASPER text and do not measure OCR or general answer accuracy. See the [measurements](specs/048-adaptive-retrieval/metrics.csv) and [selected PDF checks](specs/047-evidence-accuracy/quickstart.md).

### Installation and upgrade

Extract the full Windows ZIP and run `paper-graph.exe`, or follow the [source build guide](README.md#run-locally). The Windows package includes ONNX Runtime. Supply OCR weights and provider credentials separately.

Stop the server and back up the workspace before upgrading. Reprocess older PDFs to recover adjacent table panels. Review [provider settings and costs](docs/configuration.md#retrieval-in-chat) before enabling hosted indexing. See the [system diagram](docs/paper-graph-core.svg) and [chat flow](docs/qa-architecture.md#interactive-chat-in-v050).

## v0.4.0 — 2026-12-23

Paper Graph can now answer supported comparisons directly from the selected paper. Open a citation to check the row, caption or surrounding passage that supports the result.

### What changed

- PDF processing recovers more table rows, vector chart series and numbered equations. Reprocessing can reuse named embeddings for unchanged passages in the same paper.
- Chat checks competing values and group membership before ranking rows. It can decline when the evidence is incomplete or ambiguous. Supported local comparisons work in English and Vietnamese.
- Interactive NVIDIA chat shares one recovery attempt between the reader and reviewer. It rechecks citations and source revisions before saving. Activity shows how much time each step took.
- Optional image verification supports local vision, a configured Kaggle endpoint or explicitly enabled NVIDIA Super. Review [provider settings](docs/configuration.md) before sharing page images.
- The [earlier evaluation tools](specs/029-evidence-diagnostics/results.md) remain available separately from the interactive chat policy.

### Verification and limits

On [12 selected AirQA regression cases](specs/043-verify-table-comparisons/results.vi.md), eight answers linked to 37 matching passage highlights and four questions were declined. All 12 ran locally. Two other questions needed hosted review and took 74 and 134 seconds. These results cover known cases. Complex PDF layouts can still separate values from their headers.

### Getting started and upgrading

Follow the [source build instructions](README.md#run-locally) and see the [new system diagram](docs/paper-graph-core.svg) and [chat flow](docs/qa-architecture.md). Supply your own credentials, model weights and optional OCR runtime.

Stop the server and back up the workspace data directory before upgrading. Reprocess older PDFs to extract the new structured evidence. Hosted indexing may send changed passages to your provider and use credits.

## v0.3.0 — 2026-12-22

Paper Graph now lets you choose how each conversation finds and checks evidence. Open **Chat settings** to select a reader, embedding model, reranker, reviewer and synthesis model. Expand **Activity** on a reply to see the selected models, evidence steps, timing and citations.

### Getting started and upgrading

Follow the [source build instructions](README.md#run-locally) and review the [architecture diagram](docs/paper-graph-core.svg). This release includes source code. You supply model credentials, any local weights and the [OCR runtime and model files](specs/018-ocr-throughput/quickstart.md).

**Back up your workspace before upgrading.** Stop the server and copy the entire [data directory](docs/configuration.md#data-directory). Schema 6 migrates existing named vectors to support separate indexes per embedding model. Keep your saved provider or review the [example environment](.env.example) before enabling additional services.

**Check provider access and costs.** In NVIDIA workspaces, Auto may send questions and evidence to configured providers. Pin roles to control where data goes. Probes use sample text and may consume credits. Startup or import can index existing passages with the configured workspace provider. See [routing and billing](docs/configuration.md#retrieval-in-chat).

### What changed

- Choose 5, 10 or 20 passages per search. Confirm or cancel pending selections. Prepare a missing chat index explicitly for selected sources.
- Use NVIDIA, Groq, OpenRouter or a configured Kaggle reader. Cloudflare BGE embeddings and reranking, Cohere reranking and Kaggle retrieval endpoints are available in hosted chat. Auto temporarily skips readers after a timeout, outage or rate limit.
- Find more passages with unquoted questions and accented keywords. Search labels broader matches and preserves the original text. Numbered tables and figures can bring nearby evidence into the reader's context.
- Reject punctuation-only answers and avoid repeating the same review after a rejection. Leptos server builds now include OCR support for sparse pages.

### Known limits

A provider can pass a probe and still run out of quota. Complex questions can time out. OCR can lose Vietnamese accents and table extraction can lose row or column context. The [focused verification](specs/036-improve-grounded-answers/results.md) covers a small sample and does not establish a general speedup.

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
