# Document understanding for Release 2

A researcher can retrieve and cite captions, structured table values, and text recovered from scanned pages. The document view opens the original cited page. Unreadable material remains distinguishable from text supported by the source.

## Acceptance criteria

- Preserve caption labels and page numbers. Store bounded table rows with their own column labels when the caption, grid and headers can be matched reliably.
- Recover searchable text on image-only pages with local OCR running in the bounded extraction worker. Keep useful native text and handle OCR failures without losing other pages.
- Make figure captions searchable. Evaluate selective visual inspection for figures and charts with the same source scope and page citations.
- Record extraction coverage and citation behavior on fixtures and a matched MMLongBench-Doc sample. Keep official grading separate from offline extraction diagnostics.
