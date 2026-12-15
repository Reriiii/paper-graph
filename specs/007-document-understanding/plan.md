# Implementation plan

## Constitution check

Use the Rust extraction and ingestion crates. Keep PDF parsing, table interpretation and future OCR in the existing isolated child with explicit page, block, byte and timeout limits. Treat caption and table text as source data and preserve original pages when citing it. Keep uploaded PDFs and model weights out of Git. Exercise each path with offline fixtures.

## Design

1. Preserve figure and table caption lines in their original page. Use the pinned pdf_oxide table extractor only when a unique caption and grid can be associated. Require a clear header row and reject merged or inconsistent cells. Index bounded rows as separate passages with repeated column labels while retaining canonical text offsets.
2. Evaluate pdf_oxide's pure Rust Tract OCR backend with pinned PaddleOCR weights. Configure and test bounded scan-only recovery before making it part of the default extraction pipeline.
3. Evaluate a local multimodal model for selective page inspection. Store cited visual evidence on its original page and keep model-generated interpretations distinct from extracted text.

## Post-design check

The first implementation slice adds no dependencies, schema changes or remote calls. Any OCR feature dependencies will be vetted before enabling them. Existing source text and citation behavior fall back to native extraction if page structure is ambiguous.

## References

- [pdf_oxide table extraction API](https://docs.rs/pdf_oxide/0.3.78/pdf_oxide/document/struct.PdfDocument.html#method.extract_tables)
- [pdf_oxide feature flags](https://docs.rs/crate/pdf_oxide/0.3.78/features)
