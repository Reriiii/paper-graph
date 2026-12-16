# Validation

Run `cargo test -p notebook --example benchmark_prepare --example mmlong_eval` from the root. Use saved public benchmark inputs under data/benchmarks for the offline replays. Expect 20 rows per model pilot, 15 cases per Scholar-CS system and 1,082 rows per full MMLongBench-Doc export. Retry with duplicate input and confirm rejection without a result file.
