# Grounded recovery plan

## Constitution check before research

I. Rust in notebook only, no dependencies. II. Use only current prompt passages and valid citation IDs. III. Bound scans, reject invalid markup and avoid executing source data. IV. Add offline negative tests first. V. Keep the change inside buffered validation and its tests.

## Design

Normalize source marker syntax before validation. Keep normal complete-quotation and qualitative validation first. For otherwise refused short answers, consider only the cited passage, a matching numerical token with context and a single complete source sentence. Publish that sentence as a block quote with one live citation. Disable this path during comparison, recovery and calculation requests. Instrument a test-only offline replay using provider outputs and original prompt source IDs.

## Constitution check after design

All five principles pass with no exceptions. No new I/O on the answer path. Counters from replay are separate from full-system metrics. Missing question or passage context fails closed.
