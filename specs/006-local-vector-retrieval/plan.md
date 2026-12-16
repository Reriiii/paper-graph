# Implementation plan

## Constitution check

Use Rust, the existing SQLite database and reqwest loopback adapter. Store model-scoped vectors alongside passage IDs with cascading deletion. Validate lengths, batch identities, finite values and HTTP response size. Preserve topic isolation and existing citation validation. No new dependencies.

## Design

- Make a local embedding server optional in llama.cpp mode and configure its port and pinned model alias independently of local generation.
- Use Qwen3-Embedding-0.6B Q8_0 at native 1,024 dimensions, retaining the first 512 dimensions using the model's Matryoshka support. Cosine search normalizes implicitly. Add the retrieval instruction on query inputs only.
- Enqueue missing model-specific vectors on startup. Reuse the ingestion pipeline with bounded batches, and preserve keyword search and ingestion when local embeddings are unavailable.
- Extend vector search to select local vectors within the existing eligible passage set. Rank with exact cosine and the project's existing hybrid fusion. Existing OpenAI vectors remain on their current path. This covers current notebook sizes while keeping a single local database.
- Run regression tests and replay the paired QASPER pilot with local hybrid retrieval.

## Post-design check

No new database service, credentials, native dependencies or upload flow. Frontend selects the configured provider, and citeable passages retain original IDs and provenance.
