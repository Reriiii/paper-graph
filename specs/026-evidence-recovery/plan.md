# Implementation Plan — Evidence recovery
## Summary
Extend the Rust notebook agent with a scoped recovery pass, verified partial answers and optional
vision. Use a separate evaluation prefix. Preserve paused data and existing transport contracts.
## Technical Context
Stable Rust 2024, existing Tokio, serde, Leptos, SQLite, NVIDIA clients, PDF subprocess and fixtures.
Use existing crates only. No new native code. Verify on Windows with offline workspace tests.
## Constitution Check
Before research I–V pass. Rust only, original citations required, bounded untrusted content, scripted
offline tests and existing crate responsibilities. After design I–V pass with explicit opt-in visual
uploads, independent partial verification and scope checks. No exceptions.
## Project Structure
- notebook agent and agent/evidence handle decisions, alternate retrieval and validation.
- domain flags, web and store carry partial status without changing existing database checks.
- llm NVIDIA and metering, notebook visual, web wiring handle bounded visual inspection.
- notebook examples export diagnostic and comparison data separately from legacy runs.
## Complexity Tracking
No new dependencies. Reuse the existing isolated PDF reader, billing and provider boundaries.
