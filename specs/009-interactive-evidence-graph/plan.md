# Implementation plan for the interactive evidence graph

## Technical context and constitution check

Use Rust, Leptos and the existing SQLite workspace. Read evidence from current topic passages and saved citation snapshots. No dependency, schema migration, external API call or model permission is added. Bound passage candidates and previews. Render document text as ordinary text and use typed local identifiers in links. Fixtures exercise the normal API and comparison rules.

## Design

1. Read a bounded set of live labelled rows and cited excerpts for the selected topic. For keyword searches, reuse the existing keyword search and resolve returned passages within the same topic boundary. Hold one read snapshot while checking citations, current locations and PDF availability.
2. In the graph crate, accept structured rows with unambiguous dataset, method and value labels. Preserve explicitly labelled conditions. Group by dataset and metric and compare across papers. Distinguish identical values, conflicting reported values, changed conditions, and evidence with incomplete comparison metadata. Source text remains the provenance for each result.
3. Add an Evidence view within the topic Graph route. Provide clickable paper, evidence, dataset and metric nodes, expandable comparisons and original sources. Reuse the paper passage route and PDF endpoints. Keep the existing paper graph as the default.
4. Verify topic isolation and stale results through offline fixtures and SSR tests. Rebuild the Rust/WASM frontend and deploy locally after checks pass.

The local OCR-enabled server and its WebAssembly client use matching Leptos component-erasure settings. A server built directly with Cargo uses a matching direct client build and the standard wasm-bindgen asset name. This keeps evidence controls interactive after server rendering.

## Post-design check

The design keeps current sources in a topic-scoped repository and derives relationships without interpreting arbitrary prose as a finding. No user files or credentials enter Git. Rendering and filtering use existing application components and the new DTOs.
