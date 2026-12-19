# Verify evidence recovery

Run offline checks from the workspace root.

```sh
cargo test -p notebook --test grounding agentic::
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For the app, select NVIDIA Super. Ask for a comparison using different terminology from the source.
Look for citations to the comparison section. Ask about a second measurement that the document omits.
Verify the partial label on reload. Enable optional [page sharing](../../docs/configuration.md#nvidia)
only for documents authorized for cloud vision. Ask about a particular table on a known page.

## Public diagnostics
The commands below transmit public QASPER data to NVIDIA. Export NVIDIA_API_KEY privately.
They use a paper offset, paper count, remaining seconds, mode, and optional full question ID.
Use one job at a time to limit provider throttling.

```sh
cargo run -p notebook --example agentic_eval -- 34 1 240 recovery 726c5c1b6951287f4bae22978f9a91d22d9bef61
cargo run -p notebook --example agentic_eval -- 36 3 240 recovery-vision 818c85ee26f10622c42ae7bcd0dfbdf84df3a5e0
cargo run -p notebook --example agentic_score -- 34 1 --timings --quotes --selected data/benchmarks/026-eval/recovery-34-1-726c5c1b6951287f4bae22978f9a91d22d9bef61.jsonl
```

The text mode needs `data/benchmarks/qasper/qasper-test-v0.3.json`. The explicit vision mode also
uses locally extracted PNGs at `data/benchmarks/024-eval/test_figures_and_tables/<paper>/<file>`.
It assigns a synthetic page per image, makes captions searchable and reads pixels on demand.
Look for `available visuals` and verify that `inspect`, `vision_read` and `vision_check` ran.
The web environment switch does not apply to this explicit benchmark mode. A missing directory
means that paper has no available images. No transcripts or reference answers enter the model context.

Current predictions use the 026-eval directory. Avoid mixing builds under the same checkpoint name.
Records contain per-question timing, optional partial status and a bounded list of decisions in
`trace.decisions`. The diagnostics include generated queries and gaps and are for local evaluation only.
On a failed model call the diagnostic goes to stderr. No failed prediction is marked unanswerable.
The default scorer counts missing IDs as errors. The explicit `--selected` flag scores the supplied
IDs only. Use identical IDs when comparing runs. Check missing and failed IDs separately.
Answering a unanimously unanswerable question is a warning, not a comprehensive hallucination metric.
