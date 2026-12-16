# Release 4.5 initial results

The archived full run produced predictions for 58 of the 100 development questions. Of 84 answerable questions with positive evidence-page annotations, 43 had at least one annotated page retrieved, 36 had all annotated pages retrieved, and 28 had a citation touching an annotated page. These counts include questions without a prediction in the denominator.

Groq GPT-OSS 120B completed one request on smoke question 96 using 3,355 input tokens and 100 completion tokens. Retrieval reached both annotated pages. The system abstained, while the reference answer is 2. Local Qwen2.5-7B was given evidence from the same retrieved pages and cited both annotated pages. Its answer described how to use the button and omitted the requested count. Both answers missed the reference. One question verifies the integration and cannot show a change in model quality across the benchmark.

The run artifacts are under `data/benchmarks/release-45-groq-smoke/` and `data/benchmarks/release-45-local-smoke/`. The archived development diagnostics are saved in `data/benchmarks/release-45-archived-dev-diagnostics.json`. The benchmark used local embeddings and made zero requests to the OpenAI API.
