# NVIDIA HTTP contract
Bearer auth, HTTPS only, no redirects. Use integrate.api.nvidia.com/v1
for chat/completions (structured or plain) and embeddings (query or passage).
Use ai.api.nvidia.com/v1/retrieval/nvidia/nemotron-3.5-rerank-8b/reranking
for query and text passages. Ranking indices must form a permutation. Do
not expose service bodies or secret values to the caller.
