# Release 6 implementation plan

Recover regular numeric columns from native PDF spans when grid extraction loses headers. Require explicit headers, matching spatial columns, and reliable row labels. Reuse the existing passage index and deterministic notebook arithmetic. Test the original PDF with the local benchmark runner.

## Constitution check

I and V use the existing Rust workspace and dependency stack. II keeps page provenance and fails closed on ambiguous numbers. III keeps limits and isolated PDF extraction. IV adds offline tests for layout and answer verification.
