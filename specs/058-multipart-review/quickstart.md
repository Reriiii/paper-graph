# Verification

From the repository root, use the pinned Rust toolchain.

```powershell
cargo xtask fixtures
cargo test --locked -p notebook --test grounding multipart
cargo test --locked -p search --lib facet_tests
cargo xtask check
```

With public QASPER dev v0.3 installed under `data/benchmarks/qasper`, check the first reader window and retrieval over offsets 600–799 locally. This command uses a stub without network calls.

```powershell
cargo test --locked -p notebook --example agentic_eval compare_local_retrieval_offline -- --ignored --nocapture
```

For a live diagnostic, use a confirmed free NVIDIA account only. This sends the public question and its paper excerpts to NVIDIA. It consumes quota. Retrieval and reranking run locally. The command creates a fresh directory in the ignored benchmark data folder.

```powershell
cargo run --locked -p notebook --example agentic_eval -- --chat --free-nvidia --local-retrieval --offset 721 --limit 1 --timeout 180
```

Compare the same question ID across builds. Check each assertion against its own excerpt, including any added qualifiers. Record all refusals, errors, retries and timeouts. See [findings](results.vi.md).
