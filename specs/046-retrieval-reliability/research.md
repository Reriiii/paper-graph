# Decisions

045 measured eight NVIDIA HTTP 400 responses classified as DEGRADED by the existing deployment parser. Ordinary bad requests must not trigger a deployment cooldown. Share only model health, never document text, between background imports. Prefer complete alternative indexes through existing Auto probes. Avoid any automatic new uploads.

Keep Chat, citations and semantic search restricted to ready sources. Early keyword search can use durable body passages with an active enrichment job. Preserve old queued metadata jobs. Use a per-turn scope for local evidence without changing the saved scope.

Review accounted for 59 seconds on one correct generated answer. Removing verification there could weaken grounding. Save both reader and review calls only for fully checked local facts.
