# Frozen pilot protocol

Use build 7c4bd53, QASPER test v0.3, sorted offset 250, two papers
(1908.08917 and 1908.09283). Include all eight questions in original order.
These papers are outside the 19-question development set and absent from
previous local agentic runs checked before launch. Earlier project-wide offline
evaluations include them. Treat this as a separate pilot, never a private test.

Compare route-control and route-directed end to end with text only. This tests
the whole experimental bundle. It cannot isolate the contribution of Decision.
Keep the same index preparation, native timeouts, service settings and scorer.
Allow 6,200 s per arm. Retry missing predictions separately and show first-pass
failures. Never retry a scorable refusal.

Primary metric is mean best-reference Answer F1 over all eight attempts, with
missing results scored as zero. Also report evidence F1, paired completions,
abstentions, technical failures, retrieval degradation and model calls by role.
Retain the earlier 43/6 diagnostic and the separate single-figure smoke test as
development checks only. No release choice or prompt adjustment based on this pilot.
