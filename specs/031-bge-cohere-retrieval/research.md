# Evidence and choices
On the 20-question 029 replay the single BGE-M3 plus Cohere pair had 56.667 evidence F1 and 44.335 answer F1. The Cloudflare-only reranker scored 54.167 and 44.633 respectively. Prefer evidence coverage. Those numbers do not predict AirQA performance.

Retain full 1024-dimensional BGE vectors as in the experiment. Truncation would change the comparison. Preserve scoped lexical fusion and existing relevance checks. CLI authentication uses the installed profile, Cohere receives only scoped candidates and the query over HTTPS. No provider receives another provider's credentials.

## Reuse from experiment 029

The provider comparison lives in `specs/029-evidence-diagnostics/pilot/src/provider_retrieval.rs` at `9b11c8d`. That executable caches responses on disk and uses a dense pool of ten passages. The server implements the same model requests through its `Embedder` interface and keeps the existing keyword and vector fusion. For a typical five-result hybrid search, Cohere receives up to 24 scoped candidates. Differences in the candidate pool and reader prevent a direct comparison with the pilot scores.

Commit `63d223b` supplies the query and ranking timeouts and the regression test for scoped results during a provider stall. The new provider uses the same deadlines of eight and twelve seconds respectively.
