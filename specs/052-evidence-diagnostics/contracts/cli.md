agentic_eval --chat --offset N --limit 1..50 [--timeout 1..300] [--visuals | --replay FILE]
agentic_eval --compare CONTROL_DIR CANDIDATE_DIR
Comparison reads run.json and results.jsonl without inference and emits JSON. Invalid pairs fail. No new model call by default.
