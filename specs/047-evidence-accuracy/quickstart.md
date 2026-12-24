# Verification

Run `cargo xtask check` from the repository root. To reproduce the browser checks, use the repository's cargo-leptos build and Playwright CLI with a separate workspace containing only the public PDFs. Reprocess older PDFs with adjacent panels to populate the new row evidence. No database migration is needed.

## Public PDF checks, 2026-12-24

These three AirQA cases were selected because of known failures in 045. They are development checks, not a random sample, a benchmark score, or a latency distribution. Each question targeted one paper in a fresh conversation. Read back the saved activity and citations with Playwright.

| AirQA question ID | Observation | Result |
| --- | --- | --- |
| 82692ec9-8ee0-59c0-950d-460dc8fcc820 | NVIDIA Super, keyword search, reranking off, 10 passages. Read and review took 8.61 s overall. | Ego4D. The citation on page 3 describes the authors' own dataset preparation. |
| ef0d91b0-8648-519f-9181-ca56496723b6 | Reprocessed PDF, no API keys, 5 ms and 7 ms server activity on separate builds. | 0.033. Table 3a, page 12. All four rows cited. CSQA improved from 0.769 to 0.802. |
| bf7fe85f-b409-5a58-ac9e-ba738e5390c7 | Figure 4, page 8. With vision disabled, the app identified the page and declined to estimate. Three attempts with the opt-in NVIDIA page reader ended with HTTP 503 after retries (9.39, 9.20 and 6.20 s). | No verified live value or citation. Reopening the conversation showed the failed page verification step. |

On the final build with vision disabled, the original question again identified Figure 4. Substituting a nonexistent metric produced a refusal without a page or citation.

The opt-in page reader was enabled only in the isolated public trial process. The app renders the original page in the bounded PDF worker. If the provider successfully transcribes the two series, the second request verifies the observations against the same pixels. A caption alone never supplies numeric observations. There is no evidence that NVIDIA completed the image read in this run. Its embedding endpoint also reported HTTP 400 with a degraded deployment during background indexing. None of the measurements above used those embeddings.

## Offline checks

- Direct dataset attribution must survive review. Related work and partial name matches do not qualify.
- Adjacent panels use separate headers. Misaligned cells, missing rows, duplicate labels and invalid values cannot produce a maximum.
- A simulated reader supplies three pairs for an unrelated chart. The computed maximum decrease is 0.43 with one citation to the original page. Duplicate candidates, swapped labels, invalid observations, incomplete series and disabled verification do not produce an answer.
- The matching rules cover constrained English questions, regular two-column panels with repeated row labels, and charts with an explicit position count. The checks do not establish general chart-reading accuracy.

The final cargo xtask check passed formatting, strict Clippy, workspace and SSR tests, and WASM Clippy. The runners reported 796 passes, 9 ignored and no failures across configurations. The cargo-leptos build passed.
