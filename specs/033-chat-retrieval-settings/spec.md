# Chat retrieval settings

## User scenarios and acceptance
### US1 (P1) Tune a chat
Choose a passage embedding model and a reranker independently in the NVIDIA Chat composer. Select NVIDIA Embed or Cloudflare BGE-M3, NVIDIA Rerank, Cohere or no reranking, and optionally change the number of candidates requested. Follow-ups keep the choice. Reset restores workspace defaults. Activity records the settings of each turn.

### US2 (P1) Manage a missing index
When changing embedding models, see the number of missing passages and the provider that receives their text. Explicitly prepare only the selected ready sources. Repeating this action reuses existing vectors. Switching back keeps both indexes.

## Requirements
- Keep defaults for older clients, ingestion, search, graph, local and OpenAI configurations.
- Never send data to another provider just by opening the panel. Show provider names and warn about external processing. Reject unsupported combinations and unavailable explicit credentials server-side.
- Preserve source scope, metering, refusal and citation validation. Surface missing or degraded retrieval. Keep secrets and content out of activity.
- Allow keyboard and mobile use. Disable conflicting changes during requests.

## Success criteria
An offline test verifies independent model routing, disabled reranking, valid limits and scope checks. Playwright verifies configuration, index visibility, resetting and activity with public data. No global settings are rewritten.
