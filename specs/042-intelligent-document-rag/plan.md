# Implementation Plan 042

## Summary and technical context
Extend 041 on stable Rust, Leptos/Axum, SQLite, existing isolated pdf_oxide, OCR and metered model adapters. No new runtime or dependencies. Keep one branch and small commits.

## Constitution Check
Before research and after design, I Rust only, II authorized snapshots, deterministic proofs and validation at save, III bounded geometry and image input, no secret logs or implicit external image upload, IV red tests then offline checks and Playwright, V reuse existing crates, document blocks, source and conversation contracts. All gates pass.

## Design and project structure
- domain, notebook and web defer automatic provider probes until evidence alone cannot answer. Start timing before selection, preserve pinned settings and diagnostics.
- notebook maps supported bilingual requests to scoped calculations. Resolve groups through the paper, admit whole row/series context, bound recovery. Verify generated outputs. Reuse verified, versioned evidence without trusting prior generated text.
- extract and ingest preserve position, printed labels, verified subheadings, formula and chart context where the geometry is unambiguous. Existing snapshot and OCR routes handle pixels. Explicit server opt-in only for remote Kaggle vision.
- store retains same-paper, exact-content named vectors in atomic replacement. Preserve fresh passage IDs and historical citation behavior.
- Offline fixtures, frozen per-PDF validation set, Playwright on isolated public data, workspace and Leptos gates. No credential or personal source changes.

## Complexity tracking
No new native exceptions. Keep the existing parser isolation, graph invalidation and bounded snapshot limits.
