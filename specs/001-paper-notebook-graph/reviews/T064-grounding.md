# Offline grounding results, 2026-12-13

Run `cargo test --workspace --test grounding -- --nocapture` to repeat this check.

The production chunker and embedding stage indexed four synthetic Markdown sources
in an in-memory database. The test used `HashEmbedder` for indexing and queries.
Hybrid retrieval found all 17 expected text anchors across 14 questions within the
specified cutoffs. The relevance gate refused all four unrelated questions before
answer generation. No language model or API key was used.

| Case | Cutoff | Rank of each expected anchor | Result |
|---|---:|---|---|
| attention-logit-scale | 5 | 2 | Pass |
| causal-mask-shape | 5 | 2 | Pass |
| combining-attention-heads | 5 | 1 | Pass |
| sinusoidal-channel-pair | 5 | 1 | Pass |
| sinusoidal-shift-paraphrase | 5 | 1 | Pass |
| learned-position-rows | 5 | 1 | Pass |
| position-encoding-source-specific | 5 | 1 | Pass |
| bert-target-fraction | 5 | 1 | Pass |
| bert-corruption-mix | 5 | 1, 1, 1 | Pass |
| bert-loss-positions | 5 | 2 | Pass |
| layer-normalization-axis | 5 | 2 | Pass |
| pre-norm-order | 5 | 1 | Pass |
| residual-shortcut | 5 | 1 | Pass |
| attention-mask-vs-bert-corruption | 10 | 2, 5 | Pass |
| australian-capital | — | Refused | Pass |
| sourdough-starter | — | Refused | Pass |
| basalt-composition | — | Refused | Pass |
| yarn-rope-perplexity | — | Refused | Pass |

These results measure retrieval and the refusal gate. Checking whether generated claims
are supported by their citations still requires the answer service and the larger
reference set specified in SC-002.
