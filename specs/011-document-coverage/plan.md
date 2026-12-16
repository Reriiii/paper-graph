# Implementation plan

Reuse pdf_oxide, the optional Tract OCR backend, and the isolated extractor process. Add an inclusive, one-based range of at most eight pages. Allow empty results in window mode for inspection only. Keep the existing full-document validation and timeout path. The diagnostic CLI emits page counts and text coverage without returning document content or calling hosted models.

## Constitution check

Existing Rust dependencies and process isolation cover principles I, III and V. Preserve source page numbers and use offline regression tests for principles II and IV.

## Production recovery

Ingestion checkpoints OCR progress beside the extracted document. Bind it to the stored PDF filename, model directory, and extraction limits. Use atomic writes and retain checkpoints across failed or interrupted jobs. Start OCR only on sparse pages and run each page in an isolated worker within the remaining job deadline. Index the merged document only after extraction completes. Remove checkpoints after a successful save or deletion. Validate the result with the normal chunk and keyword-index path before running local QA.
