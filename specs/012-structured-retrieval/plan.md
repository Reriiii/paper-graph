# Release 6 implementation plan

Recover regular numeric columns from native PDF spans when grid extraction loses headers. Require explicit headers, matching spatial columns, and reliable row labels. Reuse the existing passage index and deterministic notebook arithmetic. Test the original PDF with the local benchmark runner.

## Constitution check

I and V use the existing Rust workspace and dependency stack. II keeps page provenance and fails closed on ambiguous numbers. III keeps limits and isolated PDF extraction. IV adds offline tests for layout and answer verification.

For the survey, recover two-series stacked percentage bars from aligned numeric bands and color runs within the embedded raster. Read printed values and labels from separate crops, associate the series with nearby matching legend swatches, and reject incomplete or inconsistent rows. Store supported series as bounded page-local evidence. Verify the selected series and the winning label against the original source image. Use the same local generation and embedding configuration in both evaluation arms.
