# NVIDIA QA performance and reliability
## Summary
Instrument the existing path before selecting faster settings. Compare
separate checkpoints. Preserve 024 on disk.

## Technical Context
Rust 1.100.1. Reuse tokio, reqwest, serde, tracing, the existing
agent, SQLite repositories and scorer. Local runs call hosted NVIDIA
models only on public QASPER text. No inference on local hardware.

## Constitution Check
Before research I–V pass. Rust only, unchanged citation boundary, fixed
remote hosts and bounded observations, offline tests, no new service.
After design I–V pass. Reuse workspace dependencies. No user prompts in diagnostics.

## Project Structure
1. crates/llm measures individual remote calls, retries and token counts.
   Use task-scoped, bounded data and structured logs. Distinguish the
   first HTTP response from first generated token. Instrument agent
   stages, tools and end-to-end turns without logging private content.
2. crates/notebook/examples evaluates variants on disjoint checkpoint
   paths. Test NVIDIA Super's thinking mode on selected roles, retaining
   the reader's full investigation path and review. Keep unproven modes
   in the diagnostic. Do not reduce the maximum generation length.
3. crates/llm and crates/search optimize repeated query embedding with a
   short-lived per-client cache, no cached source data or answers.
   Rerun scoped ranking and verification. Put time limits on optional
   embedding and reranking and retain keyword or fused results on failure.
4. Compare paired outcomes, latency and reliability with 024. Keep
   default quality intact. No new external API or release.

## Diagnostic refinement
A direct verdict rejected the correct derived total on an early paired
case. Test a single direct synthesis and independent support check on
the initial window. Discard uncertain or invalid candidates, retaining
the full reader, tool loop and reviewer under the original deadline.
Keep this opt-in in agentic_eval. Do not enable it in web requests.

## Retrieval reuse
The direct diagnostic spent about five seconds per rerank. Key query
vectors and scores separately by topic, role, fixed model and a SHA-256
digest over length-delimited inputs in order. Store only numeric outputs.
Recompute scoped candidates, order, answers and citations on every turn.
Reject mismatched, incomplete and nonfinite responses before insertion.

| Capability | Crate | Pure Rust | License | Maintained | Reason |
|---|---|---|---|---|---|
| Cache key | [sha2 0.11.3](https://docs.rs/sha2/0.11.3/sha2/) | Yes | MIT or Apache-2.0 | RustCrypto, active December 2026 | Already locked, no new transitive packages. Avoid retaining exact source text or relying on a short map hash. |

The existing workspace version supports Rust 1.85 and Windows MSVC.
Cargo audit reported zero vulnerabilities. The hash consumes opaque bytes
and does not parse documents. The cache lives only inside a provider client.

## Repair loops
One diagnostic timed out after two failed calculations, an invalid
generation and a cancelled synthesis. Detect repeated actions using the
evidence actually available, including the window and number of seen
excerpts. Feedback alone does not make an unchanged action productive.
Keep tool calls with new evidence and the independent final review.
Clarify the integer tool's contract in repair feedback.

## Adaptive experiment 2
Keep the first direct synthesis, tightening the output format for counts
and multi-part answers. One independent direct reviewer issues a typed
assessment of relevance, completeness, support and contradictions. On
failure, give the full reader a bounded, untrusted gap and valid evidence
IDs in the user data, never an instruction or an approved draft. Preserve
access to all tools. Reject empty or punctuation-only prose along every
v2 path. Keep original modes reproducible. Add an opt-in CLI checkpoint
prefix adaptive2, using Super's existing direct template only on quick roles.

Freeze both variants before comparing results. Evaluate sorted offsets
30–41 and 42–48 on QASPER v0.3, scoring missing predictions as zero.
Record 300 s timeouts in latency. Check credit-free offline regressions,
run workspace gates, and report disagreement between cited quotes and
paragraph attribution independently of historical F1.

## Separate repair probe
The frozen v2 run stopped one question after an uncited final synthesis.
In an isolated adaptive2-repair checkpoint, allow one fresh synthesis
after invalid citation metadata. Include only the validation issue and
original evidence. Recheck the budget, deadline, citation bindings and
review. Repeated invalid metadata must fail without emitting an answer.
Do not replace the failed row or change the original adaptive2 mode.

## Complexity Tracking
No exceptions. Limit the cache and metrics by design. Avoid adding a
second observability stack or a model runtime on the developer machine.
