# Decisions
[Embed](https://build.nvidia.com/nvidia/nemotron-3_5-embed-8b/apireference)
and [rerank](https://build.nvidia.com/nvidia/nemotron-3_5-rerank-8b/apireference)
worked in live smoke checks. Use 8B for each, with query and passage modes
and 512 dimensions verified on a query. Ultra had the most stable completed
run in [023](../023-agentic-qa/providers.md). Use it for both roles.

[NVIDIA RAG](https://github.com/NVIDIA-AI-Blueprints/rag/blob/main/src/nvidia_rag/rag_server/prompt.yaml)
separates assessment of grounding. [LlamaIndex](https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/prompts/default_prompts.py)
uses numbered context and refinement. Write original task-specific prompts
for evidence assessment, focused correction, and minimal supported answers.
Use existing Rust clients and traits. Validate bounded response reads with
[reqwest](https://docs.rs/reqwest/latest/reqwest/struct.Response.html).
