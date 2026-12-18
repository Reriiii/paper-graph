# Run the agent on Colab

Use a GPU runtime with Rust 1.100.1. Place the public QASPER v0.3 test
file at `data/benchmarks/qasper/qasper-test-v0.3.json`. Keep model servers
on loopback. The diagnostic expects the following llama.cpp aliases.

| Port | Alias | Server configuration |
| --- | --- | --- |
| 18420 | qwen3-embedding-0.6b-q8 | Embeddings, last pooling, context 2048 |
| 18421 | qwen2.5-7b-instruct-q4-k-m | Responses API with structured generation, context 8192, temperature 0, seed 22 |

Run this from the workspace root after starting both servers.

```console
cargo run --locked -p notebook --example agentic_eval -- 30 12 39600
```

The arguments select the paper offset in sorted ID order, paper count and
seconds remaining for the run. Adjust the last value to the actual session.
The example uses one shared deadline across questions. It prints a question
ID, stages and elapsed time. On the same checkout and model configuration,
rerun to skip saved questions. Save `data/benchmarks/qasper/agent-30-12.jsonl`
outside the runtime before it expires. Start a clean output file when changing
the code, data or model. Counts alone cannot validate a checkpoint's provenance.

## Service boundary

Use `AskService::run_agentic` with explicit ready paper IDs, a fresh
question, `AgentOptions` and an answer channel. Drop the receiver to cancel.
The optional reviewer must follow the same data access and billing policy as
the reader. Without a separate reviewer, the reader model receives a fresh
request. This separates prompts but can repeat the same mistakes.

The reader can request case-insensitive substring search, open excerpts by
number, produce a short joint claim, propose an integer expression or
abstain. Excerpts are ordered within papers and are at most 300 characters.
The reader sees up to 32 excerpts at once and can reopen old excerpts. A
search brings up to 16 new matches forward. The model context check can
reduce that window. Up to 10 displayed citations accompany one claim.
Search uses the ready body text available through the existing ordered
reader. When a paper exceeds its 512-row or 512 KiB limit, only initial
hits from that paper remain searchable and the prompt flags partial coverage.

Calculations support signed integers, checked addition, subtraction,
multiplication and exact division. For example, `106 + 163` with IDs
`[1, 2]` reads two quantities from the cited excerpts. Each operand must
resolve unambiguously. The model reviewer checks whether
adding those quantities makes sense. A quoted number alone proves neither
units nor group membership. No model output runs as a shell command.

The service keeps per-call provider limits and budget checks. A deadline,
cancelled channel, invalid final response or insufficient context is a
service failure. A repeated action, contradictory abstention or malformed
action or review triggers a fresh synthesis over the visible excerpts. A
separate model request then checks the proposed answer. Count all service
failures in evaluation. A reviewed abstention has outcome `NotFound`.
As in regular chat, the final source check can also withhold an answer if
source access has changed.
