# Feature Specification: Interactive evidence graph

**Feature Branch**: `009-interactive-evidence-graph`

## User Scenarios & Testing

### User Story 1 - Follow an evidence connection (P1)

Within a topic's Graph page, a researcher opens Evidence and follows a paper to a cited excerpt or a labelled experimental result. Selecting an excerpt reveals the actual text and opens the indexed passage or the original PDF page when a PDF is attached. A keyword search can surface passages for a new question.

### User Story 2 - Compare what papers report (P1)

A researcher selects a dataset or metric and sees cross-paper comparison rows for matching combinations. The graph preserves the method, value, and explicitly reported conditions. It marks matching values, differing values under the same reported conditions, and results measured under different conditions separately. Incomplete protocol information remains visible so the reader can decide whether a comparison is meaningful.

## Requirements

- Keep evidence in the active topic, limited to current ready papers. Stale citations and unavailable documents must not produce live graph nodes.
- Show claims as source excerpts, with the indexed passage and original page location where available.
- Use labelled result rows for dataset and metric connections. Leave ambiguous tables as text evidence.
- Present cross-paper comparisons side by side with a source link per result. Only infer agreement or differing values for the same method and matching explicit conditions.
- Preserve the existing paper connections and scope. Opening or filtering evidence requires no completion or embedding calls.

## Success criteria

- An offline fixture demonstrates matching reports, differing values, different conditions, incomplete comparison metadata, and exclusion of a foreign topic and a stale citation.
- The Graph page offers a keyboard-accessible evidence view with focused links, search, and dataset or metric filtering.
- The original graph route and existing paper comparison actions continue to work.
