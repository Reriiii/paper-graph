# Plan
Extend the existing Rust hosted chat, reusing the metered clients, scoped SQLite index and feedback UI. Represent optional generation routes separately from the persisted NVIDIA workspace setting. Use a per-model bounded status cache shared by inline requests and server-side Auto. Prefer usable indexed embeddings. Retain explicit consent for missing vectors. Keep source settings out of model probes.

## Confirming choices
Track the tentative choice inside the picker. Preview missing counts for the selected sources without changing the saved model or preparing vectors. Only Confirm writes to the chat draft or the OCR preference. Leave the depth control and reset action unchanged.

## Constitution before and after design
Principles I–V pass. No new dependencies, unsafe code or changed citation paths. Inference credentials and optional Kaggle service locations come from trusted local environment only. No changes to the offline and local-only modes. Additional hosted and Kaggle routes are needed for the requested fallback. Keep current process isolation for OCR and the CLI.
