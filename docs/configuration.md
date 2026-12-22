# Paper Graph configuration

Paper Graph reads `paper-graph.toml` at startup. On the first run, the server creates the file in the data directory. The startup log shows the path next to `Loaded notebook settings`.

## Data directory

The server uses the first available location in this list.

1. The directory in the server's `--data-dir` argument.
2. The directory in the `PAPER_GRAPH_DATA_DIR` environment variable.
3. The operating system's data directory for Paper Graph. On Windows, the default is `%APPDATA%\paper-graph\`.

The directory holds `paper-graph.db`, the original PDFs in `files/`, and extracted text in `extracted/`. Changing the directory opens a different workspace. Your existing files stay in the previous directory.

## Credentials and network access

The server reads credentials from the process environment and the `.env` file in the folder where you start the app. A nonempty environment variable takes precedence. The [example file](../.env.example) lists the keys. Keep credentials out of `paper-graph.toml` and version control.

| Setting | Effect |
| --- | --- |
| `NVIDIA_API_KEY` | Enables NVIDIA indexing, semantic retrieval, reranking, and chat. Without a key, you can still read PDFs, search by keyword, and explore the graph. |
| `OPENAI_API_KEY` | Enables paid model calls only when the selected provider is OpenAI. |
| `OPENALEX_API_KEY` | Enables OpenAlex as an additional source of metadata, references, and PDF links. |
| `[scholarly]` → `crossref_mailto` | Optional contact email for Crossref requests. The default is an empty string. |

DOI and arXiv imports can contact external services with any provider. The server listens only on `127.0.0.1`. In `[server]`, `port` defaults to `7878`.

## Models

The `provider` key in `[models]` selects `"nvidia"`, `"llama_cpp"`, or `"openai"`. Restart after changing providers. Paper Graph keeps each model's vector index separate. An unavailable provider does not automatically switch to another service.

### Choosing a model in Chat

Use the model menu below the message field before sending. Chat remembers your choice in the current topic and browser tab. You can change it for a follow-up. NVIDIA offers Nemotron 3.5 Super and Nemotron 3 Ultra for both reading and review. OpenAI offers the workspace default and the supported Chat models. A local workspace shows its configured model. Changing the choice leaves the workspace defaults and retrieval providers intact.

While a reply is in progress, expand or collapse the current step to follow the work. Open **Activity** above a saved answer to see the selected model, time from the beginning of the turn to each step, total time and outcome. Steps depend on the provider and the work performed. The activity record excludes prompts, private reasoning, source text and drafts. Earlier messages remain readable without an activity record.

The database upgrade adds an optional activity field. Back up the workspace before upgrading if you need to reopen it with an older server.

### NVIDIA

New installations create these settings. Upgrades preserve existing files. If you are switching, edit the existing keys under `[models]` and add any missing ones. Older files without a provider use the legacy OpenAI setting. An explicit NVIDIA provider without a model field selects Ultra.

```toml
[models]
provider = "nvidia"
nvidia_model = "super"
```

Set `NVIDIA_API_KEY` on the server and restart. Open **Settings** to verify the active model and key status.

| Role | Model ID |
| --- | --- |
| Reader, reviewer, and supporting tasks with `"super"` | `nvidia/nemotron-3.5-super-vl-120b-a12b` |
| Same roles with `"ultra"` | `nvidia/nemotron-3-ultra-550b-a55b` |
| Passage and query embeddings, 512 dimensions | `nvidia/nemotron-3.5-embed-8b` |
| Passage reranking | `nvidia/nemotron-3.5-rerank-8b` |

> [!IMPORTANT]
> With a key, indexing can send text from new and previously imported papers to NVIDIA as soon as the server starts. Use `provider = "llama_cpp"` to keep inference local.

For cost estimates, add each active model ID as a quoted key under `[prices]` with `input` and `output` rates in USD per million tokens. Use your account's rates. Missing NVIDIA prices count as zero and reranking may return no usage counts. The monthly limit cannot cap unpriced usage. See [NVIDIA diagnostics](../specs/024-nvidia-grounded-qa/quickstart.md) for details.

### Retrieval in Chat

With the NVIDIA provider, open **Retrieval** beside the answer model. Choices stay with this conversation in this browser tab. **Reset to workspace defaults** restores the settings used by new chats. Neither action changes ingestion, library search or other chats.

| Control | Choices | What leaves the workspace |
|---|---|---|
| Embedding | NVIDIA Nemotron 3.5 Embed 8B or Cloudflare BGE-M3 | The query goes to the embedding provider. Preparing its index also sends the missing passages. |
| Reranking | NVIDIA Nemotron 3.5 Rerank 8B, Cohere Rerank v5.0 Pro or off | The reranker receives the query and candidate text. Off keeps the fused keyword and vector order. |
| Passages per search | 5, 10, 20 or the configured default | Limits the initial results passed to the reader. The reader may request additional evidence. |
| Reviewer | Same as reader, Nemotron 3.5 Super or Nemotron 3 Ultra | Checks proposed answers against evidence on NVIDIA. Review stays enabled. |
| Synthesis | Same choices as Reviewer | If reading stalls, the selected NVIDIA model gets the question and collected evidence to draft an answer for review. |

Choose the reader beside Send. **Same as reader** follows that selection on each turn. A separate choice stays fixed for the conversation in this tab. **Activity** records the requested roles and shows when synthesis ran. Utility tasks such as graph descriptions follow workspace settings. Local vision and the Groq benchmark adapter are outside this NVIDIA chat workflow.

**Check models** makes a small live request per configured model with fixed sample text and a 20-second deadline per model. It tests structured generation, query embedding and reranking, and may use credits. Opening Retrieval alone sends no test requests. **Active** means the last sample returned usable output. It does not guarantee future availability or readiness of a document index. **Degraded** means the provider reported a deployment problem. Recheck after a failure or select a different model. A check never changes model selections.

Cloudflare requires a signed-in `cf` CLI on the server. Cohere requires `COHERE_API_KEY`. The answer and review still use NVIDIA. Provider calls may use credits.

When switching embeddings, check the missing passage count and narrow the selected sources if needed. **Prepare index** fills only missing vectors for those sources. Reopen Retrieval to switch back at any time. Both indexes stay available. Each reply's **Activity** records the requested models and limit. Check the steps for degraded retrieval if a provider failed.

### Cloudflare BGE-M3 and Cohere Rerank

Use this option on a workspace whose sources you can share with both providers. Install the Cloudflare CLI, run `cf auth login` as the user running the server, and set `COHERE_API_KEY` and `NVIDIA_API_KEY` in the server environment or its private `.env`. Edit the existing section in `paper-graph.toml` and restart.

```toml
[models]
provider = "nvidia"
nvidia_model = "super"
bge_cohere = true
```

At startup and import, the app sends missing passage text to Cloudflare through the signed-in CLI. Hybrid search and chat send the query to Cloudflare and the query with scoped candidates to Cohere. NVIDIA handles generation and review. Keyword search stays local. OpenAI and llama.cpp ignore this option.

Cloudflare supplies 1,024-dimensional vectors. The app combines semantic and keyword results before Cohere ranks the candidates with `rerank-v5.0-pro`. A failed query embedding leaves keyword matches available. A failed rerank preserves their fused order. Verify access with a hybrid search after indexing. The NVIDIA catalog check cannot verify the other two services.

The app checks the shared budget before requests. Retrieval calls record zero tokens, so the spending estimate and limit do not cover Cloudflare and Cohere charges. Check usage with those providers.

Set `bge_cohere = false` and restart to resume the previous NVIDIA index. Existing vectors remain separate. Back up the workspace before upgrading if you need to reopen it with an older binary. Schema version 4 requires an updated binary even with this option off.

### OpenAI

Set `provider = "openai"` under `[models]` to select this provider.

> [!IMPORTANT]
> With a key configured, Paper Graph can send passages to OpenAI for embedding as soon as the server starts. This includes previously indexed papers with missing embeddings. Model calls can incur charges before you ask a question.

| Key in `[models]` | Default | Purpose |
| --- | --- | --- |
| `answer_model` | `"gpt-6-luna"` | Default model for questions. |
| `utility_model` | `"gpt-6-luna"` | Model for supporting tasks. |
| `embedding_model` | `"text-embedding-3-small"` | Converts text to vectors for semantic search. |
| `embedding_dimensions` | `512` | Number of values in each embedding. |

The `[prices]` table lists `input` and `output` rates in US dollars per million tokens. A custom table replaces the defaults. OpenAI mode requires an entry for each configured model name. The rates determine the estimates in **Settings**.

The default `[budget]` value for `monthly_limit_usd` is `10.0`. A value of `0` disables the limit. **Estimated usage** groups costs by UTC month.

### Local llama.cpp servers

Set `provider = "llama_cpp"` under `[models]` to select local inference.

Each enabled server needs a distinct port and a model alias that matches the server's `--alias` value. Only the chat server has a port enabled by default in local mode.

| Task | Port key in `[models]` | Model key and default alias |
| --- | --- | --- |
| [Chat and analysis](../specs/005-local-qwen-provider/quickstart.md) | `local_port` defaults to `8080` | `local_model = "qwen2.5-7b-instruct-q4-k-m"` |
| [Semantic search](../specs/006-local-vector-retrieval/quickstart.md) | `local_embedding_port` is optional. The example uses `8081`. | `local_embedding_model = "qwen3-embedding-0.6b-q8"` |
| [Figure verification](../specs/014-visual-verification/quickstart.md) | `local_vision_port` is optional. The example uses `8082`. | `local_vision_model = "qwen3-vl-2b-instruct-q4-k-m"` |

Without `local_embedding_port`, local chat uses keyword retrieval. With the port set, the server queues missing vectors for ready papers at startup. Paper Graph stores local vectors by model alias.

## PDF processing

The numeric limits in `[ingest]` take positive integers.

| Key | Default | Meaning |
| --- | --- | --- |
| `max_file_mb` | `50` | Maximum size per file in decimal megabytes. The default is 50,000,000 bytes. |
| `max_pages` | `500` | Maximum pages per PDF. |
| `extract_timeout_secs` | `120` | Time limit in seconds for text extraction. |
| `concurrent_jobs` | `2` | Maximum number of jobs that run at once. |
| `ocr_model_dir` | Unset | Directory for optical character recognition models. Scanned pages require an [OCR build and model files](../specs/018-ocr-throughput/quickstart.md). |

## Retrieval and graph

Both thresholds accept values between `0` and `1`, inclusive.

| Section | Key | Default | Meaning |
| --- | --- | --- | --- |
| `[retrieval]` | `passages_per_answer` | `10` | Number of passages to retrieve for an answer. |
| `[retrieval]` | `refusal_threshold` | `0.30` | Relevance threshold for semantic matches. |
| `[graph]` | `similar_top_k` | `5` | Maximum number of similar neighbors per paper. |
| `[graph]` | `default_similarity_threshold` | `0.55` | Initial similarity threshold for new topics. |
| `[graph]` | `assisted_chat` | `false` | Allows chat to use graph relationships for supported questions. |

The server logs a warning for unknown keys. Invalid TOML or a value that fails [settings validation](../crates/domain/src/settings.rs) stops startup. The [configuration loader](../crates/web/src/config.rs) contains the complete first-run file.
