# Decisions

The 047 pilot lost a semantic rank 3 at RRF rank 27 before the 24-candidate cut. Reserve strong vector candidates before that cut and retain their ranks after scoring. For several papers preserve the highest ranked paper via its top semantic passage and interleave semantic and reranked candidates. Keep the focused comparison and graph rules intact. Avoid additional document scoring requests.

A ten-passage list overflowed the 32-excerpt budget. Increasing depth alone and round-robin splitting did not help consistently. Prefer matching sentence fragments of a clipped passage without separating rows.

When bge_cohere is set, prefer the prepared BGE-M3 index and healthy Cohere ranking. Allow the opted-in ranker on automatic keyword fallback. Explicit choices remain authoritative. Continue using existing activity records for elapsed time and model IDs.
