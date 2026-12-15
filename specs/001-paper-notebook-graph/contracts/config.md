# Contract: Local Configuration

The app reads `paper-graph.toml` from the data directory (default: the OS per-user data
directory, e.g. `%APPDATA%\paper-graph\` on Windows; overridable with `--data-dir` or
`PAPER_GRAPH_DATA_DIR`). If the file is missing on first start, a commented default is
written for the owner to fill in.

**Secrets** are read from environment variables (or a git-ignored `.env` in the working
directory), **never** from the TOML, and are never logged or returned by any API
(`get_settings` exposes only *whether* each key is set).

| Env var | Required | Purpose |
|---|---|---|
| `OPENAI_API_KEY` | in OpenAI mode | OpenAI access for Q&A, analysis, and embeddings |
| `OPENALEX_API_KEY` | optional (recommended) | DOI metadata, references, open-access PDFs (R6) |

```toml
[server]
port = 7878                 # bound to 127.0.0.1 only; there is no setting to bind elsewhere (FR-030)

[models]                    # FR-034: change models without changing the product
provider        = "openai"              # "llama_cpp" uses local generation and keyword search
local_port      = 8080
local_model     = "qwen2.5-7b-instruct-q4-k-m"
answer_model    = "gpt-6-luna"           # cost-efficient default; verify with check_models
utility_model   = "gpt-6-luna"
embedding_model = "text-embedding-3-small"
embedding_dimensions = 512

[prices]                    # USD per 1M tokens; used for cost estimates (FR-033). Update when OpenAI changes prices.
"gpt-6-luna"             = { input = 0.10, output = 0.50 }
"text-embedding-3-small" = { input = 0.02, output = 0.0 }

[budget]
monthly_limit_usd = 10.0    # 0 = no limit. Paid operations stop when reached.

[scholarly]
crossref_mailto = ""        # owner's contact email for Crossref's polite pool (optional; left empty by default)

[ingest]
max_file_mb = 50            # FR-009
max_pages = 500             # FR-009
extract_timeout_secs = 120
concurrent_jobs = 2

[retrieval]
passages_per_answer = 10
refusal_threshold = 0.30    # answer-format §4

[graph]
similar_top_k = 5           # FR-016
default_similarity_threshold = 0.55
```

In OpenAI mode, the built-in Ask models use the [OpenAI catalog's standard rates](https://developers.openai.com/api/docs/models)
when a model has no entry in `[prices]`. Add an entry to override its rate. The picker applies to
the next question and keeps the configured answer model as the default.

Local mode uses the configured llama.cpp alias for answers and analysis. Both providers retain their settings when you switch. Restart the app to change the active provider. See the [local model guide](../../005-local-qwen-provider/quickstart.md).

Validation on start-up: unknown keys → warning; invalid values → refuse to start, with a message
naming the key. A missing `OPENAI_API_KEY` doesn't stop start-up: library, keyword search and
graph work, and the Ask composer explains how to configure the key while keeping drafts editable.
