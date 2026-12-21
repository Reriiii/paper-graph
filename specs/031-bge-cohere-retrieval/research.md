# Evidence and choices
On the 20-question 029 replay the single BGE-M3 plus Cohere pair had 56.667 evidence F1 and 44.335 answer F1. The Cloudflare-only reranker scored 54.167 and 44.633 respectively. Prefer evidence coverage. Those numbers do not predict AirQA performance.

Retain full 1024-dimensional BGE vectors as in the experiment. Truncation would change the comparison. Preserve scoped lexical fusion and existing relevance checks. CLI authentication uses the installed profile, Cohere receives only scoped candidates and the query over HTTPS. No provider receives another provider's credentials.
