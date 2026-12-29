# State
The server reads free_only at startup. Public settings expose the policy and model labels. Private key values stay server-side. Rolling request windows contain timestamps and token estimates only. Limit exhaustion returns the existing rate-limit error. A blind read remains transient and cannot authorize publication.
