# Verification

From the repository root use the pinned toolchain.

```powershell
cargo xtask fixtures
cargo test --locked -p notebook --test grounding answer_coverage
cargo test --locked -p notebook --example agentic_eval compare_local_retrieval_offline -- --ignored --nocapture
cargo xtask check
```

The ignored test needs the unmodified public QASPER dev v0.3 file in `data/benchmarks/qasper`. It runs both retrieval modes on offsets 600–799 with an abstaining stub and checks the first reader window. The printed arrays report keyword first and local sparse second. The 146-question floor measures regression against the original window on this development sample. Top-ten retrieval is measured separately. The reference annotations are used only for scoring.

## Optional public diagnostic

With a confirmed free NVIDIA account and the public corpus, run each selected offset in PowerShell.

```powershell
foreach ($offset in 713,765,695,644,635,685,686) {
    cargo run --locked -p notebook --example agentic_eval -- --chat --free-nvidia --local-retrieval --offset $offset --limit 1 --timeout 180
}
```

This sends public questions and passages to NVIDIA for reading and review. It uses no hosted embeddings or reranker. See [routing details](../056-grounded-retrieval/quickstart.md) and [results](results.vi.md).
