# Local vectors for Qwen

Paper Graph uses its existing SQLite workspace as an embedded vector database. The `passage_local_vector` table stores 512-dimensional vectors keyed by passage ID and model alias. The app also keeps its FTS5 text index. Hybrid search combines the best keyword and cosine matches within the selected topic and paper scope.

The Qwen2.5-7B-Instruct answer server stays on port 8080. Run Qwen3-Embedding-0.6B Q8_0 as a second llama.cpp instance on port 8081. Set its alias to the value used in the app.

```powershell
$weights = Join-Path $env:LOCALAPPDATA 'paper-graph/qwen-embedding/Qwen3-Embedding-0.6B-Q8_0.gguf'
& .\data\local-qwen\runtime\llama-server.exe --model $weights `
  --alias qwen3-embedding-0.6b-q8 --host 127.0.0.1 --port 8081 `
  --embedding --pooling last --ctx-size 8192 --parallel 1 --n-gpu-layers 0 `
  --batch-size 4096 --ubatch-size 4096 --threads 4
```

In the existing `[models]` table of `paper-graph.toml`, add these two settings and restart Paper Graph.

```toml
local_embedding_port = 8081
local_embedding_model = "qwen3-embedding-0.6b-q8"
```

The app queues existing ready papers when it starts and embeds new papers during ingestion. Keyword retrieval remains available while vectors are being indexed or when the embedding server is offline. Restart with the embedding server available to requeue unfinished vectors. Omit `local_embedding_port` to use keywords alone. Use a fresh alias when changing the checkpoint to build a separate index. OpenAI mode retains its original vectors and settings.

The exact cosine scan is intended for local notebook collections. It has no approximate nearest-neighbor service or separate server process for the database. The similarity graph still uses its existing vector path.

- [Official Qwen3 embedding checkpoint](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/tree/a872aacee2f036e1a5586cc8e558405c8f1c400f)
- [llama.cpp server documentation](https://github.com/ggml-org/llama.cpp/blob/b13304/tools/server/README.md)
