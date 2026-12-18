# Validation
Set NVIDIA_API_KEY in the server environment or project .env. Select
`provider = "nvidia"` and `nvidia_model = "super"` in `[models]` for an
existing installation. These are the new-install template values.
Existing files with NVIDIA and no model field retain Ultra. Start a
new conversation on a ready paper. Check the citations and missing-key
banner. Run offline tests with cargo test --workspace. For the public
QASPER fixture only, export the key into the process environment and run
`cargo run -p notebook --example agentic_eval -- 30 12 10800 nvidia-super`.
The example sends selected public passages to NVIDIA. Keep outputs local.

## Application behavior

On the next server start the NVIDIA configuration can queue previously
indexed papers for embedding. Indexing and retrieval send text to the
provider. Keep `llama_cpp` selected for a local-only collection. Changing
providers preserves the separate vector indexes. The app reads the active
key from the environment first and then the working directory's `.env`.

| Role | Catalog model |
| --- | --- |
| Reader, reviewer, synthesis, support check and utility tasks | `nvidia/nemotron-3.5-super-vl-120b-a12b` |
| Same roles with `nvidia_model = "ultra"` | `nvidia/nemotron-3-ultra-550b-a55b` |
| Index and query embeddings | `nvidia/nemotron-3.5-embed-8b` with 512 dimensions |
| Passage reranking | `nvidia/nemotron-3.5-rerank-8b` |

Chat passes the same question and selected scope through the reader and
reviewer on separate requests. A new search that surfaces unseen text
resets the stall count. Three actions with no new text route the evidence
to synthesis and a support check. A normal web turn retains the existing
five-minute deadline. Cancellation drops pending inference. If reranking
fails, the fused order survives and the retrieval is marked degraded.
Keyword-only searches stay local.

The catalog provides no billing rate in these responses. Configure each
model ID as a quoted key in `[prices]` with input and output USD per million
tokens from your account. Missing NVIDIA rates default to zero. Reranking
may return no usage. The application budget cannot cap unpriced usage.

## Repeating the diagnostic

Use the public test file at `data/benchmarks/qasper/qasper-test-v0.3.json`.
The offset counts papers in sorted ID order. The time argument is the
remaining run budget in seconds. Each output resumes only its missing IDs.
Archive checkpoints before changing model, prompts, or inputs. Do not mix
checkpoints across experiments. To reproduce the final two groups, run

```text
cargo run -p notebook --example agentic_eval -- 30 6 10800 nvidia-super
cargo run -p notebook --example agentic_eval -- 36 6 10800 nvidia-super
cargo run -p notebook --example agentic_score -- 30 12 data/benchmarks/024-eval/super-30-6.jsonl data/benchmarks/024-eval/super-36-6.jsonl
```

The scorer checks the IDs and question text, rejects overlaps, and counts
missing questions as zero. It reads no key. Each row reports the ID,
outcome and two F1 fractions. The last line reports percentages.
For Ultra use mode `nvidia` and replace the `super-` file prefix with
`ultra-`. The diagnostic uses a session deadline. Some individual answers
can exceed the web timeout. See [results](results.md) for the comparison.

### Table probes

The text run never reads table images. To test a reviewed transcription,
place a UTF-8 text file under the ignored directory
`data/benchmarks/024-eval/test_figures_and_tables/<paper ID>/<image filename>.txt`.
Use the original image filename including its PNG suffix. Check every
row against the source. Tables must match the paper's own manifest.
Use `nvidia-super-tables` or `nvidia-tables` with an optional full question ID. Each table
uses its caption as the QASPER float evidence label. This is a separate
diagnostic on public data. The app does not upload PDF images to this path.
