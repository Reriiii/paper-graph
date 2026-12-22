# Decisions
- Archived punctuation-only replies passed a nonempty string check in agent/evidence.rs. Check content outside source markers before linking and at publication.
- The agent state key differentiated identical proposals by feedback availability. Deduplicate repeats without interfering with new evidence.
- A successful synthetic provider probe can remain cached after a real request fails. Prefer a short cooldown that affects future Auto choices and preserves manual routing.
- The author name normalizer already handles Vietnamese accents. Use it to find unaccented OCR text without rewriting source data. Existing English OCR cannot recover missing characters reliably.
- Caption references alone do not establish cell values. Keep the numbered context and its nearby rows available to the reviewer.
