# Release 9 implementation plan

## Summary

Add a second visual source type for bounded rendering of one original PDF page. Use the existing isolated PDF worker, local vision interface, passage storage, and citation viewer.

## Technical Context

Rust 2024, Axum and Leptos, SQLite passages, existing PDF Oxide and loopback llama.cpp. Enable PDF Oxide rendering with defaults still disabled. Use the already locked base64 encoder for the worker's existing validated data URI protocol. No provider changes.

## Constitution Check

Before research and after design, the feature remains Rust, adds no service or schema migration, requires a real scoped source for visual answers, renders in the bounded existing worker, and tests model behavior with a stub offline. Corpus files and run state remain in ignored data paths. Rust quality and SSR checks apply.

## Design

1. Add a generated page snapshot marker in the existing nonsearchable image-provenance section. Include normalized printed caption labels from the same page. Older individual image anchors remain valid.
2. Look up a page marker only for one ready PDF. Accept explicit physical page references and unique exact numbered caption labels. Bound all matching lookups and refuse ambiguous choices.
3. Try existing deterministic and original-image paths first. For supported short visual questions, pass one page from the isolated renderer to the existing two-read verifier. Leave ordinary retrieval available when the new path cannot establish an answer.
4. Extend the existing citation image route to render or decode the stored evidence type. Reuse the original-PDF page link in the citation viewer.
5. Compare Release 8 with Release 9 on original PDFs using the same local models. Pin a pilot before model calls, record all cases and limitations, and preserve the fixed controls.

## Dependencies

| Capability | Crate | License | Reason |
|---|---|---|---|
| Bounded page rendering | Existing PDF Oxide 0.3.78, enable rendering feature | MIT | Pure Rust renderer over the parser already used by the isolated worker. Uses tiny-skia, fontdb, and Rust image decoders. No standalone PDF service. |
| Data URI encoding | base64 0.23.1, already locked | MIT OR Apache-2.0 | Pure Rust standard alphabet encoder shared by existing dependencies. Reuses the worker protocol without custom encoding. |

[PDF Oxide rendering API](https://docs.rs/pdf_oxide/latest/pdf_oxide/rendering/fn.render_page.html), [base64 API](https://docs.rs/base64/latest/base64/engine/general_purpose/constant.STANDARD.html)
