# Implementation Plan: Product readiness

## Summary

Stage a Windows release in an empty directory using an explicit allowlist. Resolve the packaged site next to the executable. Reuse the topics page, settings, chat composer, saved activity and receipt reconciliation.

## Technical Context

Rust 2024, cargo-leptos, Leptos 0.8 SSR and hydrate. No new crates, API routes, model calls or schema changes. Windows x64 release with the existing OCR runtime. All workspace tests run offline.

## Constitution Check

Before research and after design I–V pass. Rust only. Preserve validated evidence, loopback policy and source isolation. Only package named build outputs. Keep all keys and user data outside distribution. Test each story and use the existing crate boundaries.

## Project Structure

### Documentation (this feature)

See research.md, data-model.md, contracts/portable.md and quickstart.md.

### Source Code (repository root)

Use xtask/src for staging, crates/web/src/main.rs for packaged asset resolution and crates/web/src/pages for first use and retry. Reuse existing UI styles in crates/web/style/main.css. No changes to answer generation.

For US3, render a single synthetic caption with the existing Rust fixture writer. Run the same text through the notebook caption regression and upload the generated file in the browser. This isolates the release path from external model availability.

## Complexity Tracking

No new exceptions. Package the already approved ONNX Runtime DLLs required by the existing OCR build.
