# Answer stream

Keep Started, Sources, Delta and Completed. After successful validation and
storage send one Delta containing the saved text. Rejected drafts never
reach the transport. On an unavailable source, return a refusal or terminal
error. Benchmarks may record private stage outcomes. Production streams
never include diagnostics or intermediate model output.
