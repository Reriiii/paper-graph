# Validate NVIDIA QA latency and reliability

## Offline checks

From the workspace root run these commands in PowerShell. Two jobs and
two test threads reduce pressure on small development machines. Run
workspace and SSR tests sequentially because they share a binary path.

```powershell
$env:CARGO_BUILD_JOBS = '2'
$env:RUST_TEST_THREADS = '2'
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p notebook --example agentic_score
cargo clippy -p paper-graph --features ssr --locked --all-targets -- -D warnings
cargo test -p paper-graph --features ssr --locked
cargo check -p paper-graph --lib --locked --target wasm32-unknown-unknown --no-default-features --features hydrate
```

## Optional hosted measurements

These commands send synthetic inputs or public QASPER text to NVIDIA.
They can consume quota. Set `NVIDIA_API_KEY` in the process environment.
The diagnostic reads it directly. Do not put it in a command, log or
checkpoint. The app's saved key and the CLI environment are separate.

Measure the provider calls saved by an identical immediate repeat.

```powershell
cargo test --locked -p llm --test nvidia_reuse -- --ignored --nocapture
```

For the paired diagnostic place the public test file at
`data/benchmarks/qasper/qasper-test-v0.3.json`. Follow
[024](../024-nvidia-grounded-qa/quickstart.md) for the fixture. Each
run indexes the selected papers independently. The last two numeric
arguments before the mode are paper count and session seconds.

```powershell
cargo build --locked -p notebook --example agentic_eval --example agentic_score
$dir = 'data/benchmarks/025-eval'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$mode = 'profile'
& target/debug/examples/agentic_eval.exe 30 12 5400 $mode 2>&1 | Tee-Object -FilePath "$dir/$mode.log"
& target/debug/examples/agentic_score.exe 30 12 --timings "$dir/$mode-30-12.jsonl"
```

| Mode | Nemotron 3.5 Super behavior |
| --- | --- |
| `profile` | Standard reasoning throughout |
| `review` | Direct verdict, standard reader |
| `draft` | Direct reader, standard verdict |
| `both` | Direct reader and verdict |
| `adaptive` | One direct synthesis and support check on an explicit, complete scope. On abstention, malformed output or insufficient support, start a fresh standard investigation. |
| `adaptive2` | Check responsiveness, completeness, support and contradictions separately. On rejection, pass a bounded gap and the cited excerpt IDs to the full reader. |
| `adaptive2-repair` | Isolated variant of v2. Permit one additional synthesis if a final draft fails citation validation. Keep its checkpoint separate. |

Direct roles request `enable_thinking=false`. Standard roles keep
provider defaults. Each attempt has up to 300 seconds within the session
budget. All modes retain model review, source checks and the existing
generation limit. The web path always uses standard reasoning.

For a separate probe append one full 40-character question ID to the
evaluation command. Its file includes the ID. Never combine a probe
with an overlapping full run. Preserve the original log and checkpoint
before resuming a run. Restarts fill missing rows, which changes the
first-pass completion rate. The scorer includes missing rows as zero
and rejects duplicates. A nonzero evaluation exit signals an incomplete
run even when other rows were saved. Keep raw text and traces local.

## Compare adaptive variants

Run the same commands above for `adaptive` and `adaptive2`. Use offset
30 and count 12 for the 43 development questions. For the separate 21
questions change both commands and the filename to offset 42 and count 7.
Preserve each original run log. See the [second comparison](adaptive2.md).

The optional offline quote audit reads already saved predictions.

```powershell
& target/debug/examples/agentic_score.exe 42 7 --timings --quotes "$dir/adaptive2-42-7.jsonl"
```

Each answered row reports citation count, quotes found in exactly one
source paragraph after whitespace normalization, and how many of these
point to a reference paragraph omitted by passage overlap. Repeated,
cross-paragraph or partial quotes may remain unresolved. This diagnostic
does not change F1 or establish semantic support.

## Read the timings

Use `RUST_LOG=paper_graph::latency=debug` in the server environment
to log numeric samples with fixed stage and status labels. Each local
evaluation checkpoint also stores the public question, answer and
citations for scoring. The timing collector retains up to 256 samples
per captured turn. Check its dropped count before interpreting totals.

- `turn` measures completed decisions including local persistence and
  scoring preparation. Indexing is outside it. `first_visible` ends at
  the first nonempty validated answer event received by the harness.
  Buffered HTTP headers do not measure time to first generated token.
- `investigation` includes retrieval, tools, generation and review.
  `retrieval` includes `query` and `rerank`. Never sum nested durations.
- Stage counts include multiple calls per turn. `--timings` reports
  milliseconds, integer median, nearest-rank p95, maximum, retries,
  backoff and cache hits for saved rows only. Inspect failed attempts
  separately in the log. Older records may lack the newer fields.
- `cache_hit` means the same client reused numeric retrieval outputs.
  Check fresh evidence selection and citations separately. Cache
  eligibility expires after five minutes and storage is capped at 32
  entries shared by vectors and score lists.
