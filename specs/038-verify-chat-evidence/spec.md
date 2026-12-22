# Verified chat comparisons and bounded recovery

2026-12-22 · 038-verify-chat-evidence

## Scenarios

1. P1. When a provider truncates or cannot decode a reply, a reader sees an operational failure. Report known usage, publish no draft, and do not pay for a synthesis retry.
2. P1. When comparing named methods on a numbered table, the user gets a cited result only if headers, scope, row, measurement direction and all alternatives can be bound. A misleading winner, ambiguous row, tie or malformed cell must not silently win.
3. P1. A user asking about a named table or a figure needs its nearby rows and labels. Recover them from the selected source only. Limit interactive recovery, including when a tool repeatedly sees new text.

## Requirements and success criteria

- FR1. Distinguish length, invalid structured output, timeout, cancellation and insufficient evidence. Keep diagnostics free of raw provider data. Account for known tokens once.
- FR2. Compute supported extrema locally. Never infer a missing model value from silence. Provide citations for the label and values, with ordinary snapshot revalidation.
- FR3. Prefer bounded same-page evidence for a unique caption and a matching definition when available. Preserve stable IDs, the user selection, provider preferences and review of general claims.
- FR4. Allow at most two interactive reads and two reviews. Preserve explicitly requested evaluation workflows except for malformed responses.
- FR5. When a split question ambiguously requests one proportion for two sets, ask which denominator to use. Preserve the question for a direct clarification. A clarification earns no benchmark credit.
- SC1. Offline controls pass for error propagation, scope, typed comparison and recovery. Check the six pilot prompts on the isolated public corpus through Playwright. Report timing, refusals, provider errors and support separately. No target for unseen data.
