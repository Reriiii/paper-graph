# Workspace navigation and interaction contract

## Routes

| Route | Required behavior |
| --- | --- |
| `/` | Topic picker. A topic opens its workspace. |
| `/topics/{id}` | Canonical workspace for the topic. |
| `/topics/{id}/ask` | Existing Ask entry into the same workspace and draft namespace. |
| `/topics/{id}/ask?paper={paper_id}` | Open a new conversation with a fixed selection of the specified ready topic paper. A missing, invalid, or unavailable paper selection shows recovery and keeps the draft editable. |
| `/topics/{id}/library` | Full source manager with its existing controls. |
| `/topics/{id}/search` and `/topics/{id}/search?mode=keyword` | Existing Search, including keyword-only recovery and restoration of search results and focus. |
| `/topics/{id}/graph` | Existing connection graph, including its paper-scoped links. |
| `/topics/{id}/notes` | Existing Notes and saved outputs. |
| `/topics/{id}/notes?tool=summary`, `?tool=compare`, `?tool=overview` | Open and identify the corresponding analysis controls. Preserve valid paper preselection. Unknown tool values show standard Notes. |

All topic tool screens link back to `/topics/{id}`. Returning in the same tab restores the
active conversation and exact draft. Preserve existing paper and citation destinations.

## Pane behavior

- **Sources** lists papers with status and existing upload, import, metadata, removal, and recovery
  controls. Ready rows allow scope selection before and during a conversation. The researcher can
  choose all ready papers explicitly. Show the current scope beside the composer. An emptied fixed
  selection must show a blocked state and a way to revise the draft scope or start a new chat.
- **Chat** shows an identifiable transcript, labeled composer, visible progress, New chat,
  conversation history, and model controls. Remember the chosen model per topic in the current
  tab. Show the user turn immediately. Scroll the transcript independently of the composer.
  Use a readable status for long work and errors. Show provisional text while streaming.
  Restore focus to the citation control when its reader closes. Preserve the original claim
  and passage layout and the saved excerpt for removed sources.
- **Tools** shows six independent entries. Search passages opens Search, Connection graph
  opens Graph, Notes opens Notes, and Summarize paper, Compare papers, and Topic overview
  open their named controls. Analysis entries leave generation to a deliberate action.
- **Responsive navigation** shows all three panels by default on desktop. Keep independent
  panel toggles in the chat header. Dividers support dragging, arrow keys, Home and End,
  and a double-click restores the default width. Remember sizes and visibility in this browser.
  Opening evidence temporarily reveals Tools. At narrow widths, expose
  Sources, Chat, and Tools with labeled buttons and an announced selected state. Inactive panes
  leave the focus order, and a pane can be opened or changed by keyboard or touch. Verify
  discovery at 1440 × 900 and no page-level horizontal overflow at 390 × 844.

## Empty and blocked states

An empty topic points to Sources. Processing and metadata-only papers show their status
and remain unavailable for selection. An interrupted upload keeps its existing retry or
unlocked-PDF recovery. When generation is unavailable, the composer gives the reason,
keeps the draft editable, and offers the current topic's keyword search. Retain setup
guidance for a missing key and a relevant Settings link when a budget prevents sending.
