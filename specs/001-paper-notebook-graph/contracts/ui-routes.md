# Contract: UI Routes (Leptos router)

| Route | Page | Stories |
|---|---|---|
| `/` | Topic list: create, rename, delete topics. Link to Settings & Usage | US1 |
| `/topics/{id}` | Topic home: tabs below; defaults to Library | US1 |
| `/topics/{id}/library` | Paper list with live status, filters, upload (drag-and-drop, multi-file), "Import DOI / arXiv ID", explicit reuse of duplicate papers, metadata edit, retry, reprocess, remove | US1 |
| `/topics/{id}/ask` | Conversations sidebar + chat. Scope selector (whole topic / chosen papers). Streamed answers with citation chips | US2 |
| `/topics/{id}/graph` | SVG graph: zoom/pan, select node/edge, details panel, filters (kind, year, author), add/hide/remove links, pin nodes, similarity threshold slider | US3 |
| `/topics/{id}/search` | Search box, hybrid/keyword toggle, filters, result list with snippets | US4 |
| `/topics/{id}/notes` | Saved notes. Actions: summarize paper, compare papers, topic overview | US5 |
| `/papers/{id}` | Paper detail: metadata, topics, references (matched ones linked), extracted text with highlight (`?passage={pid}`), "Open PDF at page" | US1, US2, US4 |
| `/settings` | Models, budget, key status (set / not set), `check_models`, monthly usage by topic and operation | FR-033, FR-034 |

Cross-cutting UI rules:
- Every citation chip opens `/papers/{id}?passage={pid}` in a side panel (FR-010).
- Paper status badges: Processing (with stage), Ready, Metadata only (with "Upload PDF"), Failed (with reason + Retry).
- When OpenAI is unavailable, the budget is reached, or no key is set, Q&A and analysis show a
  banner. Library, keyword search and graph stay fully usable (spec edge cases).
- All model output is rendered with HTML escaped (answer-format §3.5).
