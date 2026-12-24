# Evaluation protocol frozen before implementation

From AirQA test_data.jsonl, keep single-paper questions with one anchor and locally present PDF larger than 4096 bytes. Sort by descending UUID. For table then image take the first two distinct PDFs whose SHA-256 is absent from the filenames in data/eval-*/files, data/release-040/files and data/benchmarks/airqa/*/files. None of the four question IDs appeared in prior tracked specs. This controls only for known local reuse.

| Type | Question | PDF |
| --- | --- | --- |
| Table | ffb1bd4b-e55a-56c7-8d55-c7eed3f716c4 | 09c4923f-4bdf-5284-b4d5-5f471bb8963e |
| Table | ff40fb8f-a1d9-5598-91b2-2af15bbad92e | 95e1644a-230b-5b28-a025-31992e32e3f0 |
| Image | fb6b7aa4-f2e6-545e-a213-787756b919b4 | 0612cf8e-9f2c-5a82-bc12-bf17840b7b66 |
| Image | f640029c-539b-58b1-a742-05b8bb0edacb | 4ee26cdd-4e52-5090-b1c8-46f5dcdba09c |

Use a fresh workspace and a fresh conversation with one selected source per question. Send original questions once after implementation via Playwright. Limit each to 150 seconds. Record elapsed time, outcome, citations, adequacy and errors. No paid judge or replacements. Do not use these cases to tune this version. Report offline synthetic regressions separately.
