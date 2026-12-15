# Implementation plan

1. Index one dominant embedded image per eligible page as an isolated provenance passage. Preserve original page and paint order and exclude visual provenance from text retrieval.
2. Use the existing isolated PDF process boundary to decode the selected image. Recheck region identity when rendering evidence in the citation reader. Reuse the loopback llama.cpp transport for optional local vision.
3. Accept a count only when two differently phrased local observations agree. Store a standard live passage citation. Compute percentage-point differences using two unique, integer percentage values from one structured series.
4. Run an original PDF acceptance check, the fixed MMLongBench-Doc control, and offline regression tests. Save outputs in the ignored data directory and summarize results in the spec folder.

## Constitution check

All code is Rust. Citations resolve to indexed passages and the original image or chart page. PDF parsing stays in a bounded child process and the local vision request has bounded data, no tool access, and strict output checks. Default automated tests use fixtures and no paid providers. Existing pdf_oxide, reqwest, SQLite, and llama.cpp are reused.
