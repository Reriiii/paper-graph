# Contract: UI Routes (Leptos router)

| Route | Page | Stories |
|---|---|---|
| `/` | Topic list: create, rename, delete topics. Link to Settings & Usage | US1 |
| `/topics/{id}` | Topic home: tabs below; defaults to Library | US1 |
| `/topics/{id}/library` | Paper list with live status, filters, upload (drag-and-drop, multi-file), "Import DOI / arXiv ID", explicit reuse of duplicate papers, metadata edit, retry, reprocess, remove | US1 |
| `/topics/{id}/ask` | Conversations sidebar + chat. Scope selector (whole topic / chosen papers). Model selector for the next question. Streamed answers with citation chips | US2 |
| `/topics/{id}/graph` | SVG graph: zoom/pan, select node/edge, details panel, filters (kind, year, author), add/hide/remove links, pin nodes, similarity threshold slider | US3 |
| `/topics/{id}/search` | Search box, hybrid/keyword toggle, filters, result list with snippets | US4 |
| `/topics/{id}/notes` | Saved notes. Actions: summarize paper, compare papers, topic overview | US5 |
| `/papers/{id}` | Paper detail: metadata, topics, references (matched ones linked), extracted text with highlight (`?passage={pid}`), "Open PDF at page" | US1, US2, US4 |
| `/settings` | Models, budget, key status (set / not set), `check_models`, monthly usage by topic and operation | FR-033, FR-034 |

Cross-cutting UI rules:
- Every citation chip opens a reader using `/papers/{id}?passage={pid}&view=passage` for extracted
  text and links to the full paper in a new tab (FR-010).
- Paper status badges show Processing (with stage), Ready, Metadata only (with “Upload PDF”), and Failed (with a reason). Encrypted PDFs offer “Add unlocked PDF” and focus the existing topic uploader. Other failures retain Retry.
- A citation opens a reader with the cited answer context next to the passage on wide screens and above it on narrow screens. Close or Escape returns focus to the invoking citation.
- Ask puts a collapsed Conversations control above the thread at widths up to 48rem. Opening or starting a conversation closes the control and moves focus to the thread or question field. Wider layouts show the history in a sidebar.
- Returning from a Search result restores the query, mode, filters, results, scroll position, and selected link without running the search again. Within the same browser tab, Ask restores the active conversation and unsent questions after refresh or navigation. Each conversation and the new conversation keep separate drafts. A paper-scoped Ask link starts a new conversation with that paper selected.
- If the OpenAI key is missing, Ask keeps drafts editable and disables submission. The composer
  links to `/topics/{id}/search?mode=keyword` and to setup instructions in Settings.
- Paid-feature warnings and errors report when analysis or answer generation is unavailable.
  Library, keyword search and graph stay fully usable (spec edge cases).
- All model output is rendered with HTML escaped (answer-format §3.5).
