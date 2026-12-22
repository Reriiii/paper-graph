# More reliable grounded answers and source search

## User Scenarios & Testing
1. P1. As a reader I need an actual supported answer or an honest refusal, even when the model returns only punctuation and references. Retain valid numeric, formula and list answers.
2. P1. As an Auto user I want to avoid waiting for known failing services and long retries. Keep explicit choices pinned, treat evidence as untrusted and show the service used. Consider configured Cohere before Kaggle when choosing a reranker.
3. P2. As a researcher I want to locate evidence with natural questions and Vietnamese keywords, including scans with missing accents, while preserving quotes and scope. Make table and figure evidence easier to verify.

## Requirements
Preserve existing citation checks and reviewer verdicts. Bound repeat work, respect model budgets and avoid changing provider for a manual choice. Never upload sources during health checks or index a new model implicitly. Keep exact keyword results first and quoted phrases literal. Preserve original source text, citation offsets and existing indexes.

## Success Criteria
Reject the three recorded punctuation-only answer shapes. Demonstrate reduced wasted work in an offline failure case. Exercise Auto ordering, scoped keyword matches and Vietnamese text with regression tests. Compare live behavior with the diagnostic sample and report accuracy and time separately.

## Assumptions
Keep the existing providers and installed OCR engine. New model packages and a full third-party benchmark require separate evaluation. A small diagnostic cannot demonstrate superiority to NotebookLM.
