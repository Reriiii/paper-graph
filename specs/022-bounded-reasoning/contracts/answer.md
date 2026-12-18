# Answer stream

Keep Started, Sources, Delta and Completed. After successful validation and
storage send one Delta containing the saved text. Rejected drafts never
reach the transport. On an unavailable source, return a refusal or terminal
error. Benchmarks may record private stage outcomes. Production streams
never include diagnostics or intermediate model output.

For completed collection operations the benchmark record may include
`checked_value`. It carries the same value rendered with source markers in
chat. The final attempt must still have verified evidence at publication.
A changed source clears that value and records `revoked_evidence`. A scan
that fails to establish coverage records `incomplete_set`. Neither outcome
publishes an earlier draft. Existing diagnostic consumers can ignore the
optional field. The chat event schema is unchanged.
