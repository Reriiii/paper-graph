# Plan for evidence routing

## Before research
Constitution I–V pass. Rust only. Validate proposed references with the existing
evidence module. Keep sources separate from instructions. Exercise offline fixtures.
Retain one coordinator and one NVIDIA provider boundary.

## Architecture
Use explicit benchmark modes with the same audited baseline. Capture local, scoped
retrieval ranks and question windows. Replay saved inputs offline. Test an independent
witness read on difficult proposals and feed the evidence into deep review.
Lightning proposes a lookup for a gap. Decision may advise on the operation in a
separate shadow or active arm. Verify Parse hints against pixels through Super VL.
No production activation or user uploads in diagnostics.

## Dependencies
The existing reqwest 0.13.5 client uses Rust multipart support already enabled
by async-openai. Declare the feature on the consumer for clarity. No new package,
native library or transport. Reuse existing TLS, no redirect and response bounds.
Fingerprint the evaluation binary and public corpus for resumable runs.

| Capability | Crate | Pure Rust | License | Maintenance | Choice |
| --- | --- | --- | --- | --- | --- |
| Benchmark fingerprints | [sha2 0.11.3](https://docs.rs/sha2/0.11.3/sha2/trait.Digest.html) | Yes | MIT or Apache-2.0 | RustCrypto, MSRV 1.88 | Already built for llm on Windows. Dev only, no new packages. Stable digest across platforms and processes. |

## Post-design check
I–V pass. No schema changes, unsafe code or new service. Output belongs in ignored
benchmark storage. Run fixtures, workspace gates, SSR checks and scoped live probes.
