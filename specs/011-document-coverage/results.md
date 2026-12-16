# Release 5 coverage pilot

The native coverage command read pages 9–10 of the 27-page watch manual with 1,364 and 1,581 alphanumeric characters, respectively. It read pages 9–16 of the 45-page Arab Youth Survey and found zero native text blocks on all eight pages. The benchmark annotation points to page 11. The archived Release 2 OCR pass found text on pages 1–7 only.

The isolated OCR run targeted page 11 and produced one text block with 426 alphanumeric characters. This confirms recovery on a page missed by the earlier pass. OCR ran locally with the existing PP-OCRv4 checkpoints. No hosted model calls were made.

The window numbers in the JSON match the original PDFs. The pilot checks whether text exists on the selected pages. It does not grade whether extracted text preserves table or chart relationships.

Saved reports are under `data/benchmarks/release-5/`.
