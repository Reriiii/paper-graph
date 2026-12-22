# Auto model selection in chat

## User scenarios
- P1. A new hosted chat uses Auto for the reader, reviewer, synthesis, embeddings and reranking. Try NVIDIA, then other configured providers of open models, then a configured Kaggle inference server. Keep explicit selections pinned.
- P1. Open an individual picker to check only that role with synthetic samples. Show status and latency beside each choice. A failed provider must not obscure the others.
- P1. Selecting a model or OCR mode highlights a tentative choice and keeps the list open. Confirm applies it. Back, Cancel, close and Escape discard it. Keep preparing a missing index a separate action.
- P1. Selecting an unindexed embedding shows cost and scope in that picker with a remembered dismissal. Keep preparation explicit even after dismissal. Never put the explanation below the composer.
- P2. Inspect OCR where model roles are selected. Configure native text or automatic sparse-page OCR for future imports. Explain missing local prerequisites.

## Requirements and acceptance
Show the effective models in Activity. Respect credentials and metering, check only fixed endpoints from trusted configuration, and preserve scoped retrieval, citation review and prior drafts. Opening a picker never sends workspace content. Use existing compatible indexes or require explicit preparation. No implicit reindex, OCR rerun or cross-provider fallback for a manual selection. Keep local-only and OpenAI workspaces isolated. Test automatic ordering, provider failures and backward compatibility offline and verify desktop/mobile flows with Playwright.
