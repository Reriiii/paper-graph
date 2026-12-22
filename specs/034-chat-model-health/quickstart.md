# Verification
Run cargo xtask check and cargo leptos build. In an isolated NVIDIA workspace, use Playwright to check models, inspect independent statuses, choose different roles, send a scoped question, reopen Activity and reset. Confirm no source text leaves the workspace for checks.

## Playwright observation, 2026-12-22
Two checks returned usable responses for Super, Ultra, BGE-M3 and Cohere. Both NVIDIA retrieval deployments reported DEGRADED. These are point-in-time results. The panel stayed in place during the final check and the controls fit at 360 pixels.

On a single public paper, Super received ten passages retrieved with BGE-M3 and Cohere. Ultra reviewed the answer. Chat returned Kendall-tau distance with one citation in 6.9 seconds. The tab kept both role overrides after reload and resetting preserved Activity. Synthesis was tested with an offline stalled-reader fixture.
