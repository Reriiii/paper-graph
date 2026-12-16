# Implementation plan

1. Index one dominant embedded image per eligible page as an isolated provenance passage. Preserve original page and paint order and exclude visual provenance from text retrieval.
2. Use the existing isolated PDF process boundary to decode the selected image. Recheck region identity when rendering evidence in the citation reader. Reuse the loopback llama.cpp transport for optional local vision.
3. Accept a count only when two differently phrased local observations agree. Store a standard live passage citation. Compute percentage-point differences using two unique, integer percentage values from one structured series.
4. Run an original PDF acceptance check, the fixed MMLongBench-Doc control, and offline regression tests. Save outputs in the ignored data directory and summarize results in the spec folder.

## Constitution check

All code is Rust. Citations resolve to indexed passages and the original image or chart page. PDF parsing stays in a bounded child process and the local vision request has bounded data, no tool access, and strict output checks. Default automated tests use fixtures and no paid providers. Existing pdf_oxide, reqwest, SQLite, and llama.cpp are reused.

## Readiness follow-up

Replay selected development failures against original annotated pages to separate evidence content from page selection and answer validation. Keep benchmark annotations in the evaluation commands. Refine the existing question splitter so that punctuation before an instruction or an option list does not create a separate retrieval goal. Derive counts from explicitly numbered procedures in the normal scoped answer passages, rejecting gaps, ambiguous candidates, and incomplete passage boundaries. For a question supplying a percentage and asking for a survey response, require a matching topical caption plus a unique value in consecutive label–value rows. Store the source excerpt behind the ordinary citation. Evaluate the same local model and embeddings on both revisions.

The local benchmark runner can replay questions against a copy of a completed local benchmark index. Use its saved one-paper conversation scopes to recover the question-to-source mapping. This gives both revisions the same indexed input and allows transport failures to be replayed without re-embedding documents.

Recover URLs in filled rectangles from the existing PDF Oxide path and text geometry APIs during isolated extraction. Keep the evidence in a dedicated page-local passage. Resolve eligible URL questions deterministically with the existing topic and source scope. Existing documents gain layout evidence when reprocessed.

Validate numerical sentences that omit the quotation marker through the same complete-excerpt matcher used for marked quotations. The stored citation contains the matching source text, and an altered value or an unrelated citation still fails validation.

Extend the existing single-image verifier with typed color and visible-label queries. Reuse the scoped image lookup, isolated decoder, local transport, and durable citation. Accept a color from a closed vocabulary or a short literal label that can be displayed safely. Compare the result against the existing text path on whole original PDFs, including absent targets and cases reserved before implementation.
