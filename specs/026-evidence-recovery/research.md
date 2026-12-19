# Decisions
[PaperQA2](https://github.com/Future-House/paper-qa/blob/main/src/paperqa/agents/tools.py)
separates evidence collection, resetting and completion. Keep a history even on context reset.
[LangGraph](https://docs.langchain.com/oss/python/langgraph/agentic-rag) retries after rewriting.
[LlamaIndex](https://github.com/run-llama/llama_index/blob/main/llama-index-core/llama_index/core/query_engine/retry_query_engine.py)
uses evaluation feedback. Apply these patterns to selected papers only. A mandatory number of calls
wastes time when no lead remains. An unsupported draft cannot be published on exhaustion.
The earlier table probes in 024 justify reading primary cells on demand. Do not infer values from captions.
