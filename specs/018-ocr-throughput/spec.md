# Faster offline OCR for MMLongBench-Doc

As a researcher I want to index sparse visual pages once with the same PP-OCRv4
weights and inspect the cost separately from retrieval and generation. A run
must detect missing OCR before answering questions. Preserve page numbers,
region coordinates, native pages, process isolation and resumable extraction.

Acceptance requires matching evidence on a timed sample of real pages, offline
regression tests for window recovery and the existing default build. Keep the
current portable OCR option and avoid changing generation or evaluation rules.
