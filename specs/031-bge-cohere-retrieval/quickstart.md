# Verification
Sign in with cf auth login. Provide NVIDIA_API_KEY and COHERE_API_KEY via the server environment or .env. In a separate public workspace set provider = "nvidia", nvidia_model = "super" and bge_cohere = true under [models]. Build with cargo leptos build. Start paper-graph serve --data-dir pointing at the test workspace. Use Playwright to verify Settings and run a hybrid query with multiple candidates on a ready paper. Expect scoped hits without degraded retrieval. Omit the switch to return to NVIDIA retrieval. Run cargo xtask check for offline checks.

## AirQA smoke check on 2026-12-21

The copied pilot workspace had 15 ready PDFs and one prior extraction failure. Startup queued 15 papers for BGE indexing and a restart queued zero. Playwright submitted one scoped hybrid search per ready PDF. All returned five hits in scope. Nine completed without degradation on the first pass. The other six succeeded when repeated with six seconds between searches.

A separate burst on the final build reproduced a Cohere HTTP 429 on request 11 within a minute. The response omitted Retry-After. The app flagged degraded retrieval and preserved the fused results. Space benchmark calls out and record degraded requests separately.

The single chat check for question `04f6fcad-edd9-577c-b089-ae167567ef47` cited the selected paper but returned `AUPR`. The expected answer was `refinement`. The search checks establish scope and availability only. A full AirQA evaluation is still needed to measure answer quality.
