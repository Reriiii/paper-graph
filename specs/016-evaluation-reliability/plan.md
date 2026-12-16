# Benchmark preparation plan

## Constitution check before research

I. Use Rust examples in notebook. II. Preserve marker provenance and explicitly flag unresolved evidence. III. Parse input as data, reject invalid identifiers and never execute predictions. IV. Start with offline regression fixtures. V. Extend the two existing examples. No new dependencies or native exceptions.

## Implementation

Prepare a versioned scoring copy in benchmark_prepare. Validate the entire batch before creating an output and reject overwrites. Use exact case IDs for QASPER and per-system Scholar-CS cohorts. Use the original MMLongBench-Doc question positions to materialize missing records and separate failed from abstained outcomes. Keep existing report mode compatible with filtering a larger predictions file. Apply the same transformations to both arms, preserving raw output. Run the published QASPER evaluator as an external verifier and test the failure cases locally with one build job.

## Constitution check after design

All five principles pass. Outputs remain in ignored local data. No network, model or database writes are needed for evaluation. External grades are invalidated whenever scoring text changes.
