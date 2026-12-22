# Implementation plan for retrieval pair 031

## Summary
Expose an explicit NVIDIA retrieval choice for Cloudflare BGE-M3 followed by Cohere Rerank v5.0 Pro. Use it for the AirQA validation workspace. Keep generation, scope, citation validation and existing installation defaults intact.

## Technical context and project structure
Use low reasoning effort for Nemotron 3.5 Super answer calls to reduce long waits. Keep independent review, output limits, Ultra and metadata generation unchanged.

For the scoped trial fixes, separate composer controls from text, shorten graph labels and let clicks reach edges. Stream only stage changes before publication. Bind inline excerpt IDs to visible evidence before independent review and retain the existing citation snapshot checks. Test with offline fixtures and a small Playwright replay.

Rust 2024, Tokio, reqwest and SQLite. Domain owns provider identifiers. Store migrates named vectors. Ingest and search agree on dimensions and ranking. The llm crate implements the metered embedding interface. Web loads the switch and credentials on the server and displays the choice.

## Constitution check
Before research and after design, I–V pass. Rust only, no changes to grounding, bounded data transport and redacted errors, isolated offline tests, no new worker or service. Verify with cargo xtask check and a Playwright lookup of public AirQA data.

## Complexity tracking
Use the existing Cloudflare CLI as an external client for the user's signed-in profile. Its OAuth session remains outside the app. No embedded interpreter or new application language. Reuse workspace tempfile 3.27.0 in llm on the server for a private short-lived JSON request file to avoid exposing text in shell arguments. Existing MIT or Apache-2.0 dependency, Rust 1.63 minimum, default getrandom, no new native dependency or unsafe code.
