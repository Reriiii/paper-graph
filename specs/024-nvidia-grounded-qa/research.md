# Decisions
[Embed](https://build.nvidia.com/nvidia/nemotron-3_5-embed-8b/apireference)
and [rerank](https://build.nvidia.com/nvidia/nemotron-3_5-rerank-8b/apireference)
worked in live smoke checks. Use 8B for each, with query and passage modes
and 512 dimensions verified on a query. Ultra had the most stable completed
run in [023](../023-agentic-qa/providers.md). It was the initial choice for
both roles. Repeated timeouts in 024 prompted a separate trial of
[Super](https://build.nvidia.com/nvidia/nemotron-3.5-super-vl-120b-a12b/build).
Both roles use the same configured model throughout a turn.

[NVIDIA RAG](https://github.com/NVIDIA-AI-Blueprints/rag/blob/main/src/nvidia_rag/rag_server/prompt.yaml)
separates assessment of grounding. [LlamaIndex](https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/prompts/default_prompts.py)
uses numbered context and refinement. Write original task-specific prompts
for evidence assessment, focused correction, and minimal supported answers.
Use existing Rust clients and traits. Validate bounded response reads with
[reqwest](https://docs.rs/reqwest/latest/reqwest/struct.Response.html).
