# Chat model availability and roles

## User scenarios
- P1. From Retrieval, check all six NVIDIA workspace model options without sending workspace content. Distinguish successful calls, missing keys, outages, timeouts, throttling and rejected or unusable responses.
- P1. Use the current answer model for reading, choose another reviewer and select a model for synthesis when the reader stalls. Defaults follow the reader. Reset and subsequent turns preserve the expected scope.

## Requirements
- Show the connection status and latency for each model, even if another provider fails. Make live checks explicit and warn about provider usage.
- Restrict checks to fixed synthetic inputs and supported clients. Preserve metering, access checks and source boundaries. Do not change any setting or infer success from the provider catalog.
- Keep validation, review and citations mandatory. Record model choices in Activity, distinguish conditional synthesis and keep earlier conversations readable.
- Explain the scope of utility, local vision and evaluation models. Leave non-NVIDIA workspaces and benchmark overrides unchanged.

## Acceptance
Offline tests cover mixed role dispatch, legacy requests and probe failure isolation. Headless Playwright verifies checks, model selection, persistence and resetting on desktop and mobile.
