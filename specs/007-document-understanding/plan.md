# Implementation plan

## Constitution check

Use the Rust extraction and ingestion crates. Keep PDF parsing, table interpretation and future OCR in the existing isolated child with explicit page, block, byte and timeout limits. Treat caption and table text as source data and preserve original pages when citing it. Keep uploaded PDFs and model weights out of Git. Exercise each path with offline fixtures.

## Design

1. Preserve figure and table caption lines in their original page. Use the pinned pdf_oxide table extractor only when a unique caption and grid can be associated. Require a clear header row and reject merged or inconsistent cells. Index bounded rows as separate passages with repeated column labels while retaining canonical text offsets.
2. Use pdf_oxide's pure Rust Tract OCR backend with pinned PaddleOCR weights. Run it as an optional second extraction process when the native result has a sparse page or no readable text.
3. Evaluate a local multimodal model for selective page inspection. Store cited visual evidence on its original page and keep model-generated interpretations distinct from extracted text.

## Post-design check

The first implementation slice adds no dependencies, schema changes or remote calls. Any OCR feature dependencies will be vetted before enabling them. Existing source text and citation behavior fall back to native extraction if page structure is ambiguous.

## References

- [pdf_oxide table extraction API](https://docs.rs/pdf_oxide/0.3.78/pdf_oxide/document/struct.PdfDocument.html#method.extract_tables)
- [pdf_oxide feature flags](https://docs.rs/crate/pdf_oxide/0.3.78/features)

## OCR dependency decision

Use the existing pdf_oxide 0.3.78 dependency with its optional `ocr-tract` feature for server builds that enable OCR. The crate uses MIT or Apache-2.0 terms and is already built on Windows. The feature adds Tract's maintained Rust ONNX backend and its transitive dependencies. It avoids the separately distributed ONNX Runtime binaries required by the `ocr` feature. The known API loads detection and recognition weights from explicit files. Use public Apache-2.0 PaddleOCR weights and a pinned English dictionary. Verify Windows builds with the feature enabled before enabling the setting locally.

The OCR worker attempts up to 32 sparse pages per document. It stops starting new OCR pages after 60 seconds, limits the detection image to a 640-pixel side, and shares the existing extraction deadline with the native process. Native text survives an OCR process failure or timeout. OCR model files come from server configuration.

## Pilot decisions

The matched extraction slice contains three image-only PDFs and three native-text PDFs. Optimized local OCR indexed 23 of 113 scanned pages and recovered some text from each previously unreadable PDF. The native-text group yielded 46 separately indexed captions. Its tables kept their native text when grid or header association was ambiguous.

A separate four-question vision pilot supplied the benchmark's annotated page to Qwen3-VL-2B-Instruct Q4_K_M. Adding the page image produced one correct answer. Both chart questions failed even with the page supplied. The app keeps caption and OCR retrieval as its document evidence paths. This evaluation reports neither learned page selection nor a leaderboard score.

The six-question matched comparison yielded zero exact answers in each arm. OCR made three previously unavailable cases searchable. Two evidence pages fell beyond the OCR coverage, and the relevant cover-page text was missing for the third. The comparison also exposed a model refusal with a citation marker. Treat this as a refusal before streaming and allow the existing evidence recovery to run.
