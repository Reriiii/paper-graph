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
| `GROQ_API_KEY` | Enables Groq GPT-OSS 120B. |
| `GOOGLE_API_KEY` | Enables manually selected Google Gemini 3.5 Flash-Lite. |
| `OPENROUTER_API_KEY` | Enables manually selected GLM 5.3 Free and, outside free-only mode, GPT-OSS 120B. |
| `COHERE_API_KEY` | Enables Cohere reranking for hosted chat and the optional BGE-M3 workspace configuration. |
| `KAGGLE_INFERENCE_KEY` | Authenticates the trusted HTTPS inference routes you supply in `KAGGLE_CHAT_URL`, `KAGGLE_EMBED_URL` and `KAGGLE_RERANK_URL`. |
| `OPENAI_API_KEY` | Enables paid model calls only when the selected provider is OpenAI. |
| `OPENALEX_API_KEY` | Enables OpenAlex as an additional source of metadata, references, and PDF links. |
| `[scholarly]` → `crossref_mailto` | Optional contact email for Crossref requests. The default is an empty string. |

DOI and arXiv imports can contact external services with any provider. The server listens only on `127.0.0.1`. In `[server]`, `port` defaults to `7878`.

## Models

The `provider` key in `[models]` selects `"nvidia"`, `"llama_cpp"`, or `"openai"`. Restart after changing providers. Paper Graph keeps each model's vector index separate. In an NVIDIA workspace, [Auto](#retrieval-in-chat) can choose another configured service before a turn. A failed turn is never replayed automatically.

### Choosing a model in Chat

For ordinary OpenAI and llama.cpp chat, paper summaries and topic overviews, each generated draft that passes citation checks needs one extra review call to the same model. This can increase latency and billed usage. The review receives the question, cleaned draft and only the passages it cites. The server checks the returned statements, marker order and literal quotes. A rejection withholds the draft. A failed review reports an error. If an optional follow-up fails, an already reviewed partial answer can remain.

Direct source lookups and the dedicated NVIDIA chat workflow keep their existing checks. Earlier answers are unchanged. Verify important claims in the original passages. The model can misread even an exact quote.

Use the model menu below the message field before sending. Chat remembers your choice in the current topic and browser tab. You can change it for a follow-up. NVIDIA offers Nemotron 3.5 Super and Nemotron 3 Ultra for both reading and review. OpenAI offers the workspace default and the supported Chat models. A local workspace shows its configured model. Changing the choice leaves the workspace defaults and retrieval providers intact.

While a reply is in progress, expand or collapse the current step to follow the work. Open **Activity** above a saved answer to see the selected model, time from the beginning of the turn to each step, total time and outcome. Steps depend on the provider and the work performed. The activity record excludes prompts, private reasoning, source text and drafts. Earlier messages remain readable without an activity record.

The database upgrade adds an optional activity field. Back up the workspace before upgrading if you need to reopen it with an older server.

### Free-only mode

Edit the existing `[models]` section, then restart the updated server.

```toml
[models]
provider = "nvidia"
free_only = true
bge_cohere = false
```

**Confirm that NVIDIA, Google and Groq accounts have no paid billing before enabling their keys.** The server cannot inspect account plans. A monthly limit of zero disables the spending cap. It does not enable free-only mode. Free-only mode defaults to off and records allowed inference at zero estimated cost. It blocks OpenAI, paid OpenRouter models, Kaggle, Cloudflare and Cohere for inference. Local llama.cpp is also allowed. Scholarly downloads and metadata lookups are separate.

In this mode Auto keeps hosted inference on NVIDIA. When the NVIDIA index is missing or unavailable, Chat can use **Local sparse vectors** and **Local term ranking**. You can also select them in **Retrieval**. They use the existing text index, fill open slots with simple word variants and reorder matches by vocabulary and adjacent terms. They need no model download or API key. They can miss paraphrases. An unavailable NVIDIA reranker also falls back to local ranking. **Off** still skips reranking. A hosted reader still receives the question and passages. With no ready reader, choose a model explicitly. Use **Reset chat to Auto** if a saved selection is blocked. Opening a menu skips provider checks.

To cross-check an answer, choose **Reader → NVIDIA Super**, then **Retrieval → Reviewer → Google · Gemini 3.5 Flash-Lite** or **Groq · GPT-OSS 120B**. Only choose a service allowed to receive your content. For prose in interactive chat a different reviewer first receives the question and evidence without the draft. The second call compares its reading with the proposed answer and original evidence. Each draft can use two reviewer requests. Invalid or unavailable readings withhold the draft. Auto review uses the reader and skips this extra call.

For a standalone yes/no answer in interactive chat, the reviewer gets the question and evidence without seeing the draft. This uses one review call, even with a separately selected reviewer. Chat checks that the conclusion agrees, the scope matches, the reviewer flags no conflict and quoted text occurs in the cited excerpts. Auto can use the same model twice. Both readings can still make the same mistake.

For a single complete source with labelled table rows, try `In Table 4, what is ROUGE-2 for Cedar?` or `Trong bảng 4, Error của Birch là bao nhiêu?`. A direct lookup requires a unique row and column and returns the original number with its row citation. A caption alone cannot supply a missing cell.

| Additional service | Local requests per rolling minute / 24 hours |
| --- | --- |
| Google Gemini | 5 / 50 |
| Groq | 10 / 100 |
| OpenRouter `z-ai/glm-5.3:free` with zero price caps | 20 / 50 |

These are local safeguards per server process. Restarting clears them. Provider limits and other apps sharing a key can reduce availability. Groq also reserves an estimated 8,000 tokens per minute and 200,000 per day, with at most 1,024 output tokens per call. Upstream throttling pauses the affected route. NVIDIA keeps its existing retry rules.

### NVIDIA

New installations create these settings. Upgrades preserve existing files. If you are switching, edit the existing keys under `[models]` and add any missing ones. Older files without a provider use the legacy OpenAI setting. An explicit NVIDIA provider without a model field selects Ultra.

```toml
[models]
provider = "nvidia"
nvidia_model = "super"
```

Set `NVIDIA_API_KEY` on the server and restart. Open **Settings** to verify the active model and key status.

With `nvidia_model = "super"`, visual inspection is optional. Set `PAPER_GRAPH_NVIDIA_VISION=1` in the server environment and restart to enable it for this server. Remove it and restart to disable it. The default is off. Enable this only for workspaces whose pages may be shared with NVIDIA.

The PDF worker renders the selected image or full page locally. With NVIDIA vision enabled, the server sends the image and question to NVIDIA. A second request sends the image, question and proposed transcription for verification. Both requests use the metered client and can incur charges. Follow the page citation to check the original. Documents indexed without page snapshots may need reprocessing.

A configured local vision reader takes priority. In NVIDIA workspaces, you can also set `KAGGLE_VISION_URL`, `KAGGLE_VISION_MODEL` and `KAGGLE_INFERENCE_KEY` on the server. This selects your HTTPS chat completions endpoint ahead of NVIDIA vision. It receives the selected image or page and question twice for independent readings. The two answers must agree. Leave the vision variables unset to keep images local. Pinning the text reader does not select the vision service.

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

In an NVIDIA workspace the **Reader** button starts on **Auto**. Open **Retrieval** for the other roles. The reader is remembered per topic in this tab, and retrieval choices follow each conversation. **Reset chat to Auto** restores automatic routing and the default passage count. OpenAI and local workspaces keep their own models.

Select a model or OCR mode to preview it. **Confirm** applies the highlighted choice. **Cancel**, the back arrow, closing the dialog or pressing Escape keeps the saved choice. For an unindexed embedding, review the passage count before confirming. Only the separate **Prepare** button sends passages for indexing.

**Outside free-only mode, Auto can send your question and evidence to another configured provider.** Pin individual roles before sending to limit which providers receive content. For ordinary chat, Auto checks providers after local document checks when retrieval is still needed. Graph pairs use a separate preflight. The workspace default Nemotron is checked first, followed by the other NVIDIA reader. A selection stays pinned until you change it. Auto does not replay failed answers on another service.

The NVIDIA client keeps up to 32 numeric query vectors or reranking results in memory for five minutes. Reuse requires the same topic, model, query and, for reranking, the same ordered excerpts. A new single-source conversation can also reuse one matching positive review for 60 seconds. That in-memory entry includes the request text and is removed on replacement, a later expiry check or shutdown.

| Role | Auto order | What the provider receives |
|---|---|---|
| Reader | NVIDIA Super or Ultra, Groq GPT-OSS 120B, OpenRouter GPT-OSS 120B, Kaggle Qwen3 8B | Question and evidence |
| Reviewer and synthesis | Follow the reader, or pin either separately | Proposed answer and evidence for review. Synthesis only runs in explicit agent evaluations that request recovery |
| Embedding | NVIDIA Embed 8B, Cloudflare BGE-M3, Cloudflare BGE Large EN, Kaggle Qwen3 Embedding, then keyword search | Query for an existing index. Only explicit preparation sends missing passages |
| Reranking | NVIDIA Rerank 8B, Cloudflare BGE, Cohere Rerank v5.0 Pro, Kaggle BGE, then off | Query and candidate passages. Configured providers may charge for reranking |

With one ready paper, Chat checks stored evidence before Auto probes providers. This also works in **All sources** while only one paper is ready. A printed caption or a simple author count can be answered locally. For a count, the full author list must match a byline on page one in publication order. Check the cited line if extraction mixed names with affiliations. Ordinary interactive NVIDIA chat uses up to two reads and two reviews. The last read can only propose an answer, calculate or abstain.

Outside free-only mode, opening a role checks its models with fixed sample text, except Gemini and GLM Free. Results are reused for 60 seconds, with a 12-second deadline per check. Checks may use credits. **Active** means the sample succeeded. **Degraded** indicates a deployment problem.

Automatic NVIDIA indexing waits up to 15 seconds per batch. After a timeout or an unavailable deployment, background indexing skips that model for 60 seconds. Explicit index preparation can retry immediately. Auto can use another complete, responsive index. If it falls back to keywords, **Activity** shows how to recover. To build a different index, select the papers, open **Retrieval → Embedding**, choose a provider and review the passage count before confirming. Preparing the index sends those passages to that provider.

When a hosted chat request times out, encounters a service outage or reaches a rate limit, Auto skips that reader for the next 60 seconds. A longer rate-limit delay can extend this period up to one hour. Pinned models stay pinned. NVIDIA chat retries a transient HTTP failure at most once and skips the retry if the requested delay exceeds four seconds.

On the Search page, **Keyword only** can find indexed passages while metadata, vectors and graph links are still processing. Author and year filters may have incomplete data until the paper is ready. Chat and hybrid search require ready sources.

Keyword search first looks for all query terms. If an unquoted search has no hits, it tries accent folding and, for questions containing a question mark, matches individual keywords. The result banner identifies these broader matches. A quoted phrase keeps the original search rules. Source text and highlights always use the stored passage.

A ready index must cover every selected source. Outside free-only mode, if no index is ready, Auto uses keyword search. Automatic reranking then stays off unless the workspace has enabled the Cloudflare and Cohere pair below. In that case, only a healthy Cohere ranker can receive keyword candidates automatically. A pinned reranker can still score keyword results. Off always skips reranking. Choosing an embedding manually shows the missing count in that menu. **Don’t show this again** hides the cost reminder in this browser across topics and sessions when local storage is available. Preparing still requires a click. Back up the workspace before upgrading. Schema 6 copies existing named vectors to support the additional index.

Set `GROQ_API_KEY` or `OPENROUTER_API_KEY` on the server for GPT-OSS. Cloudflare uses a signed-in `cf` CLI. Cohere requires `COHERE_API_KEY`. Configure prices to reflect your plan. The default GPT-OSS estimate is $0.15 input and $0.60 output per million tokens. Unpriced calls can consume provider credits even when recorded cost is zero.

Kaggle CLI login does not start an inference service. For a trusted deployment, set a separate `KAGGLE_INFERENCE_KEY` bearer token and the full HTTPS URLs for the supported routes. Keep credentials out of URLs. Restart the server after changes.

- `KAGGLE_CHAT_URL` accepts OpenAI Chat Completions with JSON schema and usage counts for `Qwen/Qwen3-8B`.
- `KAGGLE_EMBED_URL` accepts OpenAI embeddings for `Qwen/Qwen3-Embedding-0.6B` with 512 dimensions.
- `KAGGLE_RERANK_URL` accepts `model`, `query` and `documents` for `BAAI/bge-reranker-base` and returns indexed scores.

**PDF text & OCR** applies to future extractions across the workspace. Auto uses local PP-OCRv4 on sparse pages when installed. The panel checks build support and file presence. **Native PDF text only** persists `ingest.ocr_disabled = true` without removing configured checkpoints or reprocessing sources.

### Cloudflare BGE-M3 and Cohere Rerank

Use this option on a workspace whose sources you can share with both providers. Install the Cloudflare CLI, run `cf auth login` as the user running the server, and set `COHERE_API_KEY` and `NVIDIA_API_KEY` in the server environment or its private `.env`. Edit the existing section in `paper-graph.toml` and restart.

```toml
[models]
provider = "nvidia"
nvidia_model = "super"
bge_cohere = true
```

At startup and import, the app sends missing passage text to Cloudflare through the signed-in CLI. Workspace hybrid search sends the query to Cloudflare and the query with scoped candidates to Cohere. With this option enabled, chat Auto checks BGE-M3 and Cohere first, then the remaining models in their usual order. On automatic keyword fallback, Cohere may still receive the question and scoped passages and charge for reranking. Choose Off to prevent this. Pin a specific pair under Retrieval to avoid automatic selection. Activity shows the resolved models and time spent choosing them. Workspace keyword search stays local. OpenAI and llama.cpp ignore this option.

Cloudflare supplies 1,024-dimensional vectors. The app combines semantic and keyword results before Cohere ranks the candidates with `rerank-v5.0-pro`. A failed query embedding leaves keyword matches available. A failed rerank preserves their fused order. Verify access with a hybrid search after indexing. The NVIDIA catalog check cannot verify the other two services.

The app checks the shared budget before requests. Retrieval calls record zero tokens, so the spending estimate and limit do not cover Cloudflare and Cohere charges. Check usage with those providers.

Set `bge_cohere = false` and restart to resume the previous NVIDIA index. Existing vectors remain separate. Keep a backup from before the upgrade if you need to reopen the workspace with an older binary.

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

NVIDIA chat also honors an explicitly configured `local_vision_port` for supported single-paper image questions. The verifier sends the question and selected image to the loopback service. Leave the port unset to keep this off. Use a port distinct from the app, local generation and embedding ports. Normal hosted text retrieval and generation still use the selected providers.

For timing diagnostics, set `RUST_LOG=info,search::hybrid=debug,llm::metered=debug`. The search event separates query embedding, local ranking and reranking. Structured generation events include the role, elapsed time, status and token counts when available. A cancelled request can end without a provider result.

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
