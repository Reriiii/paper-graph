# Implementation plan

Reuse pdf_oxide, the optional Tract OCR backend, and the isolated extractor process. Add an inclusive, one-based range of at most eight pages. Allow empty results in window mode for inspection only. Keep the existing full-document validation and timeout path. The diagnostic CLI emits page counts and text coverage without returning document content or calling hosted models.

## Constitution check

Existing Rust dependencies and process isolation cover principles I, III and V. Preserve source page numbers and use offline regression tests for principles II and IV.
