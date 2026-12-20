# Evidence diagnostics

See the [five-paper provider comparison](pilot/README.md) for the later retrieval and audited reader experiments, including first attempts, paired deltas and retries.

## Archived replay

All 53 saved rows (27 distinct test questions) replayed without modifying any answer. Missing attempts score zero on the full slice. Each row below shows the same predictions with two paragraph projections.

| Archive | Completed | Answer F1 | Passage evidence F1 | Quote evidence F1 |
| --- | ---: | ---: | ---: | ---: |
| control-43-6 | 19/19 | 49.915 | 38.743 | 46.455 |
| witness-43-6 | 18/19 | 46.880 | 34.357 | 40.607 |
| control-250-2 | 8/8 | 40.457 | 32.738 | 44.345 |
| directed-250-2 | 8/8 | 33.043 | 38.988 | 42.262 |

The eight-question ordering reverses. These deltas measure the evaluator. They give no evidence of improved generated answers. Quote intersection establishes location only. It cannot verify that every claim follows from a quote.

Reproduce with `agentic_score 250 2 --split test --spans --against data/benchmarks/028-eval/route-control-250-2.jsonl data/benchmarks/028-eval/route-directed-250-2.jsonl`. Omit `--spans` to use the original exported evidence.

## Development pilot on 2026-12-20

The preregistered first paper was 1503.00841 with four answerable questions. We used the same NVIDIA Super reader and audit, restricted to a single read without investigation. These numbers cannot estimate release quality, refusal accuracy on unanswerable questions or leaderboard performance.

| Context | Saved | Answered | Answer F1 | Evidence F1 | Total input tokens |
| --- | ---: | ---: | ---: | ---: | ---: |
| NVIDIA hybrid | 0/4 | — | — | — | — |
| SQLite FTS5 | 4/4 | 2 | 26.691 | 16.667 | 24,355 |
| Full body and abstract | 4/4 | 4 | 47.718 | 50.000 | 83,345 |
| Annotated source paragraphs | 4/4 | 4 | 52.741 | 100.000 | 6,257 |

Each completed arm made eight successful generation requests and no repeat attempts. The hybrid arm had one shared indexing timeout after 220.009 seconds, before any reader request. None of its four questions was refused. The annotated arm uses reference locations, which makes its evidence score particularly easy to maximize. It cannot serve as an inference policy.

### What changed across the four questions

| ID prefix | FTS5 selected → visible annotated paragraphs | Observed failure |
| --- | --- | --- |
| 50be4a | 2/3 → 1/3 | Keyword and full readers cited examples of prior knowledge outside the annotated set. The reference reader named the concept directly. |
| 6becff | 1/1 → 1/1 | All three readers supplied the three terms. The keyword reader cited an additional paragraph. |
| 76121e | 1/2 → 1/2 | The keyword audit could not verify that the examples were the tasks actually studied. The full reader answered but cited neither annotated paragraph. |
| 02428a | 2/6 → 1/6 | The keyword audit found no operational definition of robustness in the citations. The other readers gave longer explanations with low token overlap. |

The keyword window retained 4 of 6 question-paragraph matches present in selected passages. Six other matches were already absent at selection. These are availability counts. A partial paragraph may lack the required fact. Full text made all 12 available but did not reliably select the annotated ones. This justifies testing context packing and evidence selection separately. It does not justify disabling review. Both keyword refusals followed a rejected draft, confirmed in the decision trace. The pilot build recorded a generic missing-fact stop reason. The subsequent reporting fix distinguishes audit rejection.

### Run identity and outage

The first build (649c6aa1) completed reference and full text with Answer F1 63.455 and 47.933. The first hybrid attempt failed during indexing. Separate requests to the NVIDIA 8B and 1B embedding and 8B ranking services returned HTTP 400 with DEGRADED. Super continued to respond. The direct checks establish service unavailability at that time only. They cannot establish remaining credits.

We introduced keyword retrieval as an explicitly labeled diagnostic, then reran every arm under a single frozen binary. The table uses only that second build. Different outputs on repeated questions show why four questions cannot settle policy. [Reproduction instructions](quickstart.md) cover scoring and first-attempt counts.

- Development corpus SHA-256 `2ae7ee62a65b1c4225791c70de80c2aad4e8998cf1fd4f09a53103db4f21af93`
- Comparison executable SHA-256 `d7d6412b695341148349fc2040e7c3d58713d60fa55d9f4f65782f98d9587f59`
- Local artifacts in ignored `data/benchmarks/029-eval/dev/` and `data/benchmarks/029-eval/pilot-649c6aa1/`. The final scorer was rerun on the frozen outputs. Later deadline, diagnostic and lookup bookkeeping changes were tested offline.

### Decision

Keep production routing unchanged. Repeat hybrid under a healthy service on a frozen build, then compare packing with fixed candidates and input budget on additional development papers. Require blind claim review and separate product tests for multi-paper, visual and unanswerable requests before promotion.
