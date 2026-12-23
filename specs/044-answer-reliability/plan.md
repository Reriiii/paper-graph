# Implementation Plan: Answer reliability

## Summary

Reuse bounded ordered source reads and validated citations for deterministic table and panel ranking. Verify comparative reader evidence by source before review. Evaluate against synthetic fixtures and the preselected public PDFs.

## Technical Context

Rust 2024, pinned workspace toolchain, existing notebook, search, store and web code. No dependency, transport or schema changes. Local comparisons use a maximum of two ordered bodies and ten final excerpts. No change to other providers or experiments.

## Constitution Check

Before research and after design, I–V pass. Rust only. Every result uses authorized passages, peer citations and source revision validation. Input stays untrusted and bounded. No new tools or prompts triggered by source content. Offline regression fixtures precede fixes. Existing modules own their responsibilities.

## Project Structure

### Documentation (this feature)

See research.md, data-model.md, contracts/chat.md, quickstart.md and evaluation.md.

### Source Code (repository root)

crates/notebook/src/agent.rs and agent/{table,panels,evidence}.rs, crates/notebook/tests/grounding/agentic.rs and fixtures/grounding/agentic. Test the web integration through Playwright CLI.

An additional UI smoke test exposed ambiguous table ownership. In crates/extract/src/pdf/layout/banded.rs check the immediate area below the ruled grid for another table caption. Reject ambiguous structured rows in the isolated worker, retaining original text. Use synthetic geometry for the regression. The four frozen runs remain on the original build and are never reused for scoring a fix.

For the follow-up review, extend interactive proof completion before the existing audit. Only add neighbouring prose within the cited passage for a single yes/no citation and contiguous numeric fragments for rankings. Check explicit English and Vietnamese multi-source requests before expanding the proof. Use synthetic tests and report any replay separately from the frozen sample.

## Complexity Tracking

No exceptions.
