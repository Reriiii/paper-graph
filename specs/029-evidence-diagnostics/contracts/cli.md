# Evaluation interface

- `agentic_eval OFFSET COUNT SECONDS [--split dev|train|test] MODE [QUESTION_ID]`
- `agentic_score OFFSET COUNT [--split dev|train|test] [--spans] [--timings] [--quotes] [--selected] [--replay] [--against CONTROL] PREDICTIONS...`
- `agentic_score OFFSET COUNT --split dev --attempts HISTORY`

Route modes now default to dev with output under `data/benchmarks/029-eval/<split>/`. Older non-route modes and historical scoring default to test. Specify the split explicitly for new runs. Image adapters use test-only fixtures. Fixed readers reject test. Legacy rows lacking split identity can only be scored as test.

The modes `route-reader-retrieved`, `route-reader-keyword`, `route-reader-reference` and `route-reader-full` are diagnostic. Reference takes the union of exact unique paragraph matches from all annotations. It excludes ambiguous, unavailable, visual and empty references. The other arms do not deserialize labels. None of these modes are accessible through the web app.

New text routes export paragraphs touching a non-whitespace part of the published quote. `--spans` recalculates that projection for both sides of a comparison. Partial replay, invalid IDs, altered quotes and inconsistent source offsets are errors. Visual labels keep the previous image mapping.

Attempt history contains run identity, paper and question identifiers, statuses and numeric stage diagnostics. Index events belong to a paper. Per-question events track start, terminal result and exclusions. A saved prediction stops further attempts. A stopped process can leave an unmatched start. Provider retries inside a question are distinct from repeated evaluations of that question.

The final lookup event reports total matches, available unseen IDs, delivered results and delivered unseen IDs after prompt fitting. Semantic novelty still requires a separate evaluation.
