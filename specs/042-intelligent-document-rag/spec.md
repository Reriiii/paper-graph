# 042 Intelligent Document & Adaptive RAG

Branch 042-intelligent-document-rag. Baseline 041 at 763a5b1.

## User scenarios and testing

### US1 (P1) Answer without unnecessary network calls
With one selected source and Auto settings, a complete local comparison should answer even if model services are unavailable. A remote turn should show provider selection in the elapsed time. Test with cold and warm caches, missing evidence and changed source scope.

### US2 (P1) Ask equivalent questions
English and Vietnamese readers asking the same comparison should get the same result and evidence for the group, metric and winning value. Reject ambiguous requests, ties and incomplete evidence. For generated responses require verification before publication. Reuse verified work only within authorized scope and source version.

### US3 (P1) Read scientific documents
Retain page, location, structure and confidence for supported table rows, multi-level labels, shaded alternatives, chart series, figures and equations. Match a figure or formula to the relevant passage. Support local OCR and configured vision, including opt-in Kaggle where available. Reprocess incrementally and preserve citation history. Fail safely on unsupported layouts.

### US4 (P2) Verify changes and resource use
An operator can reproduce offline positive and negative checks, evaluate public held-out PDFs, see time, calls, tokens and failure categories, and compare against 041. Keep costs bounded with existing providers.

## Requirements and edge cases

FR1 Bypass unnecessary probes, preserve authorization, cancellation, model choices, activity and failure reporting. FR2 Reuse validated local evidence and bounded retrieval with context, one recovery and conditional review. FR3 No answer from missing data. Keep untrusted document text separate from instructions. FR4 No new paid service or implicit disclosure of private files. FR5 Test malformed layouts, conflicting membership, scope changes, unsupported visuals and provider failures.

## Key entities
Source revision, page region, labelled values, visual snapshot, evidence selection, calculation, activity and evaluation case.

## Success criteria
Zero model calls for the frozen local comparisons with Auto, all positive cases have resolving citations, negatives never invent answers, and elapsed activity includes selection. Report coverage, failures and usage on held-out documents separately. Release requires green quality gates and evidence of improvement on other documents.

## Assumptions
No new paid API. Existing privacy settings and resource limits apply. Remote latency is accepted. No automatic bulk reprocessing or release publication.
