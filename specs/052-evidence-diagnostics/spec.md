# 052 · QASPER evidence diagnostics
## User scenarios and testing
### US1 · Identify the point of failure (P1)
Given a limited dev run, inspect ordered retrieval candidates, reranking, each actual reader window, repair, refusal, review and timeout. Distinguish missing evidence from a nearby quotation. Without an observed stage report unknown. Never present paragraph overlap as proof of correctness.
### US2 · Include visual sources (P1)
Given local dev assets, opt into tables and figures, identify cited sources and retain the original text baseline. Reject missing or unsafe inputs. No new inference on default runs.
### US3 · Compare versions (P1)
Given two saved runs on identical questions, compare original F1, whitespace-corrected evidence, denominators, latency and outcomes without credentials. Refuse mismatches. Continue accepting 051 logs.
## Requirements
- FR-001 Keep public dev identity checks, explicit limits, progress, deadlines and secret-free local output. No automatic benchmark runs.
- FR-002 Keep labels out of inference. Export normalized paragraph boundaries and auditable exact scores. Classify observable failures with conservative labels.
- FR-003 Include the visual mode in the run manifest and prevent silent input fallback.
- FR-004 Pair by ID, include failures as zero and show completed pairs separately.
## Success criteria
Synthetic tests distinguish a dropped candidate from a dropped window, preserve citations and paired denominators across versions, and reject unsafe assets. No changes to production answer policy or dependencies.
