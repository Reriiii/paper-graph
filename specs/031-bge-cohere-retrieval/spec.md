# Search with BGE-M3 and Cohere

## User scenarios and testing

### US1 (P1) Search uploaded papers
A researcher selects Cloudflare BGE-M3 and Cohere Rerank v5.0 Pro, keeps NVIDIA generation and receives cited answers from selected papers. A question with different vocabulary from the source should find the relevant passage. Restarting the app indexes only missing passages for the selected model. Keyword searches never contact a model.

### US2 (P2) Understand availability
Settings identify which services receive papers and questions. If a service is unavailable, researchers can still use keyword search. If reranking fails, the original candidate order survives and search reports reduced quality.

### Edge cases
Missing credentials and malformed replies must never expose secrets or mix up papers. Existing libraries keep their current services until the user opts in.

## Requirements
- FR1 Use the selected retrieval pair for ingestion, hybrid search and chat. Limit evidence to the selected sources.
- FR2 Keep existing indexes intact. Changing retrieval services and switching back must preserve earlier work.
- FR3 Preserve citation checks, usage controls and refusal behavior. Never log paper content or credentials.
- FR4 Explain activation, data sharing, costs and rollback. Keep local and OpenAI behavior unchanged.

## Success criteria
A public document supports a hybrid lookup with both services available. All citations in the scoped scenario resolve to the selected paper. No new provider receives content from a library using its previous configuration.

## Assumptions
The researcher has a Cloudflare account with Workers AI access and Cohere credentials. The choice prioritizes evidence quality in experiment 029.

## Usability regressions from the scoped trial
Keep the question field usable with long model names on desktop and mobile. Show real reading and review progress without exposing drafts. For Vietnamese questions, explain insufficient evidence in Vietnamese within the selected scope. Identify compared papers by short titles and attach citations to their claims. Graph labels must leave connection targets accessible.
