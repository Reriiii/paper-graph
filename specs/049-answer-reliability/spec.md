# 049 · Source resolution and answer reliability

## User scenarios and testing

### US1 · Resolve the paper (P1)
When several papers are eligible and the question depends on an unnamed study, ask the user to select a source. A unique named paper or an unambiguous follow-up to a previously cited paper can narrow the turn. General questions and explicit comparisons must still search across the selection.

### US2 · Check each claim (P1)
A reader asking what the authors did must not receive results from related work as the authors' own. An unsupported negative is different from a documented negative. Verify claim support before publication and decline if the evidence is incomplete. Test both supported and unsupported replies, split evidence and malformed output.

### US3 · Preserve complete evidence (P2)
Compare the reranker order with semantic blending on the previous diagnostic and new papers. Prefer relevant passages with enough context for verification. Preserve grouped rows, scope, direct lookups, bounded recovery and model choices.

## Requirements
- FR-001 Use only authorized, ready sources. Never extend the source selection from history or generated content. Treat removed sources, stale citations, ambiguous names and unsuccessful history as unresolved.
- FR-002 Clarifications are actionable, citation-free and require no generation. A single-source clarification must not permanently change the conversation.
- FR-003 Distinguish a study's evidence from background examples, related work and missing information. Require evidence for every independent assertion, with valid excerpt identifiers.
- FR-004 Preserve the existing call and prompt limits. No new providers, credentials, schema migrations or automatic indexing.
- FR-005 Report retrieval, first context, grounded answers, clarification, refusal, errors and latency separately. Retain failures.

## Success criteria
The regression cases must decline unsupported assertions while retaining positive controls. Compare matched inputs against the 048 baseline and record coverage and limitations for an independent sample. Check the offline quality gate and interactive behavior.

## Assumptions
Ordinary interactive NVIDIA chat is the target. Keep explicit experiments, graph pairs and other providers compatible. Public QASPER text only for live tests. No general accuracy claim from these small sets.
