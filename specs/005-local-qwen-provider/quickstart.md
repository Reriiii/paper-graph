# Choose a model provider

Paper Graph keeps both providers in `paper-graph.toml`. Change `models.provider` and restart the app to select one. Existing workspaces without this setting continue to use their OpenAI configuration.

```toml
[models]
provider = "llama_cpp" # Set to "openai" to switch back.
local_port = 8080
local_model = "qwen2.5-7b-instruct-q4-k-m"

answer_model = "gpt-6-luna"
utility_model = "gpt-6-luna"
embedding_model = "text-embedding-3-small"
embedding_dimensions = 512
```

Keep your existing OpenAI prices, budget and `.env` key. Local mode uses the local model for Chat and utility tasks, skips OpenAI calls, and uses keyword retrieval with Release 1 query decomposition and recovery. Workspaces can switch back to OpenAI generation and embedding search using the same indexes.

## Start the local model

Use [llama.cpp build b13304](https://github.com/ggml-org/llama.cpp/releases/tag/b13304) or a compatible release with the Responses API. Download both official [Qwen2.5-7B-Instruct Q4_K_M shards](https://huggingface.co/Qwen/Qwen2.5-7B-Instruct-GGUF/tree/293ca9a10157b0e5fc5cb32af8b636a88bede891) into the same directory. Pass the first shard to the server.

```powershell
& .\data\local-qwen\runtime\llama-server.exe --list-devices
$weights = Join-Path $env:LOCALAPPDATA 'paper-graph/qwen25/qwen2.5-7b-instruct-q4_k_m-00001-of-00002.gguf'
& .\data\local-qwen\runtime\llama-server.exe `
  --model $weights `
  --alias qwen2.5-7b-instruct-q4-k-m --host 127.0.0.1 --port 8080 `
  --ctx-size 8192 --parallel 1 --device Vulkan1 --n-gpu-layers 8 --jinja --no-context-shift
```

Use the device shown by `--list-devices`. For a CPU-only run, remove the device flag and set `--n-gpu-layers 0`. Keep the server running while using Paper Graph. On Windows the normal app configuration is `%APPDATA%\paper-graph\paper-graph.toml`, unless a data directory override is set.

Open Settings and choose **Check saved models** to confirm reachability. Kaggle remains an option for running the same weights in a notebook and retrieving batch predictions. Its private loopback server lives inside the notebook session.
