# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Paper Graph serves a solo researcher reviewing papers on their own computer.
They need to judge whether the original evidence supports a finding before
using it in a comparison, a note, or further research.

## Product Purpose

Help the researcher answer questions about a collection of papers and verify
each claim. The highest priority is the path from an answer to the exact
passage that supports it. Success means the researcher can read that passage
in context and return to the answer without losing their place.

## Positioning

The topic library supplies the evidence for answers, search results, and
notes. A citation opens the stored source text. The graph gives the researcher
another way to explore the collection by distinguishing references between
papers from connections based on similar content.

## Operating Context

The researcher works in a local desktop browser, sometimes in a narrow window.
They create a topic, upload PDFs or import a DOI or arXiv ID, and check which
papers are ready. They can ask across ready papers or select a subset, inspect
citations, and save useful answers, summaries, and comparisons as notes.

## Capabilities and Constraints

- A metadata-only record needs a PDF before its passages can support an answer.
  Show processing failures per paper and explain how to recover.
- The library, PDF viewer, keyword search, and existing graph work without an
  OpenAI key. Generation, embeddings, and semantic search use OpenAI. Identifier
  imports contact scholarly providers.
- The notebook stores papers, indexes, conversations, and notes locally.
  Configured model requests can send relevant text to OpenAI. Keep model
  choices, usage, estimated costs, and spending limits visible in Settings.
- The application uses Rust, Leptos, and Axum. It listens on loopback and
  serves one local workspace.

## Brand Commitments

Use the name Paper Graph. Keep the interface minimal, with deep blacks and
grays as the owner's preferred direction.

## Evidence on Hand

- [Feature specification](specs/001-paper-notebook-graph/spec.md) describes the
  research workflows and success criteria.
- [Answer contract](specs/001-paper-notebook-graph/contracts/answer-format.md)
  defines citation and evidence handling.
- [Grounding fixtures](fixtures/grounding/) cover supported questions and
  questions the papers cannot answer.
- [Local setup and privacy](README.md) describes storage and provider access.

## Product Principles

1. Make each sourced claim verifiable. Keep citations close to claims and
   preserve access to the supporting text when an answer becomes a note.
2. State when the papers provide too little evidence. Mark missing comparison
   data as “Not reported” and clearly label any explicitly requested
   ungrounded answer.
3. Keep the scope of a question clear. Make it easy to tell which papers
   were eligible to contribute evidence.
4. Keep local research usable when a provider is unavailable or a budget
   limit has been reached.

## Accessibility & Inclusion

Preserve keyboard access, visible focus, and descriptive control labels
throughout the path from a question to its sources. Keep paper titles,
passages, and citation controls readable in narrow browser windows.
