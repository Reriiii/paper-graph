# NVIDIA grounded QA implementation plan

## Technical context and constitution check
The existing workspace has Rust traits, a named vector store, reqwest and a
single-turn agent. Reuse them. Add no dependency, sidecar or unsafe code.
Pre-research I–V pass. Keep public evaluation separate from application data.

## Design
1. Add an NVIDIA provider in domain, llm and web. Prefer it in new config.
   Keep explicit providers and the original namespace for legacy settings.
   Forward query embedding and reranking via the metered retrieval trait.
   Model IDs and service hosts are trusted constants. Check status, schema,
   response sizes, retry hints, indices and dimensions.
2. Use scoped retrieval and reranking before the reader. Track actual
   progress across different searches. Give stalled evidence a fresh
   synthesis and independent support decision. Keep deterministic citation
   and calculation validation. Do not fabricate missing table cells.
3. Extend the Rust agent diagnostic to include live indexing and reranking.
   Retain seed selection, checkpoints and paragraph scoring. Compare to 023.
4. Wire chat and ingestion, add offline tests, run fmt, clippy and tests.

## Operational follow-up
Ultra returned repeated rate-limit errors and timeouts during the live
trial. Expose Super as an explicit NVIDIA generation choice under the same
contract. Keep roles consistent and checkpoints separate. Do not switch
models mid-answer. Validate selection in configuration, metering, request
dispatch and the local diagnostic.

Use Super in the new-install template after four consecutive Ultra
timeouts. Keep Ultra available explicitly and preserve previously saved
settings. Publish a fully written template using the existing tempfile
dependency so concurrent first starts cannot read legacy defaults from
a transient empty file.

## Post-design check
I Rust only. II Scoped verified citations. III Untrusted data separated from
instructions, no redirects or raw output logs. IV Offline fixtures and
isolated public diagnostic. V Existing crate boundaries, no exceptions.
