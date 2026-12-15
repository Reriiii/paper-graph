# Local vector retrieval

Local Qwen users can choose hybrid retrieval with a local embedding server, keeping lexical search, evidence selection and citations. Index existing and new ready papers into persistent SQLite vectors. Keep local model namespaces isolated from each other and from the existing OpenAI embeddings. If the embedding service is unavailable, keyword retrieval and ingestion remain usable. Preserve OpenAI settings and paid behavior.

Verify recovery from unavailable embeddings, topic and paper scope, vector-space isolation, and deletion during reindex. Measure the combined result with the saved matched QASPER pilot, keeping Qwen generation and scoring fixed.
