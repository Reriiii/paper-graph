# Free hosted research and cross-model review

## User scenarios and testing
### US1 · Zero-budget workspace (P1)
A researcher can enforce free routes for model operations including manual choices, automated fallback, background indexing, reranking and service checks. Opening a menu must not spend quota. With no eligible routes, local evidence remains available. A configured key alone cannot establish a free plan.
### US2 · Multiple providers (P1)
A researcher can explicitly choose Gemini via GOOGLE_API_KEY and a fixed free GLM endpoint. The reviewer can differ from the reader. A different remote service must not silently receive evidence in free mode. Keep paid configurations usable when explicitly outside free mode.
### US3 · Quota and evaluation (P1)
A researcher can limit provider traffic, see rate-limit failures and compare how different reviewers decide on the same synthetic questions and evidence. Reject missing or malformed approval.

## Edge cases
Stale paid model selection, invalid settings, missing key, billed plan with the same model ID, unavailable free model, empty quota, simultaneous calls and untrusted document instructions.

## Requirements
- FR1 Enforce allowed providers on the server for every inference role. Keep the existing monthly spending setting independent.
- FR2 Keep secrets local and out of logs. Use documented provider-specific endpoints and no paid fallbacks. Require explicit confirmation for account-dependent free tiers.
- FR3 Retain citation checks, allow separate reader and reviewer choices, bound short-window and daily quota consumption and preserve errors.
- FR4 Provide a reproducible offline comparison and optional zero-budget live testing using synthetic data only.
- FR5 Withhold a near-verbatim single-source claim that inserts an unsupported detail into the quoted wording, even if a reviewer would approve. Preserve ordinary paraphrases and report pre-review rejections separately.
- FR6 Allow the operator to run the existing QASPER chat diagnostic unattended on up to 200 public dev questions using NVIDIA alone. Reuse case-by-case progress, saved results and timeouts. Never start a network benchmark during setup or access private sources.

## Success criteria
If hosted embedding is unavailable, free NVIDIA diagnostics should continue on local keyword retrieval with reranking off. Stop on local indexing failures before counting unasked questions. Record the retrieval policy per question. Allow an explicit keyword diagnostic. Keep different retrieval policies separate.

No blocked route reaches a transport in regression tests. Test role selection, quota boundaries, invalid responses, supported and unsupported citations. Report observed calls separately from simulated tests and explain remaining risk.

## Assumptions
Applies to the application and its new comparison workflow. Independent developer tools have their own explicit credentials. Provider tiers are controlled by the account owner. Free quotas may change.
