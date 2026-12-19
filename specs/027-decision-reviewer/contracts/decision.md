# Decision scoring contract
POST /v1/systemone at integrate.api.nvidia.com with the NVIDIA credential.
Use nvidia/nemotron-3.5-decision-8b, serialized untrusted state and named noul questions.
Validate model identity, answer names, type, finite probabilities and usage. Record
decision_review separately from the reader's decision. Keep the existing time and byte limits.
Initial conservative acceptance requires at least 0.90 for each positive assessment
and at most 0.10 for contradiction. These experimental thresholds are uncalibrated.

After the initial run, cap the optional score request at the smaller of 15 seconds
and one quarter of the remaining turn. An elapsed check records provider_fallback
with reason review_deadline and resumes generative review. Provider errors use
provider_error. The existing overall turn deadline still applies.
