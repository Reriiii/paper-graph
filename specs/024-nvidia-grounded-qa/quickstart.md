# Validation
Set NVIDIA_API_KEY in the server environment or project .env. Select
`provider = "nvidia"` in [models] for an existing installation. Start a
new conversation on a ready paper. Check the citations and missing-key
banner. Run offline tests with cargo test --workspace. For the public
QASPER fixture only, export the key into the process environment and run
`cargo run -p notebook --example agentic_eval -- 30 12 10800 nvidia`.
The example sends selected public passages to NVIDIA. Keep outputs local.
