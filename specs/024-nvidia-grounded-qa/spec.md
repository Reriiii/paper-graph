# NVIDIA grounded QA

Branch `024-nvidia-grounded-qa`, 18 December 2026

## User scenarios and testing

### US1 • One inference provider (P1)

A notebook owner selects NVIDIA once. New sources are indexed in a separate
space. Questions rank scoped text, read it and review answers under the same
credential. A missing credential never activates another service. Verify
with distinct fake keys, an old index and a fresh notebook.

### US2 • Reliable answers (P1)

A reader gets a concise answer with verifiable evidence, or learns why
support is missing. Verify changing searches without results, paged matches,
incorrect totals, missing table cells and conflicting drafts.

### US3 • Comparable runs (P2)

A maintainer can repeat the public diagnostic, compare coverage, error rates,
latency and answer/evidence overlap against the same 43 IDs.

## Requirements

- FR1 New notebooks prefer NVIDIA. Honor explicit existing choices and
  preserve existing local-only workflows. Keep credentials server-side.
- FR2 Index passages and questions in the correct modes. Rerank candidates
  within scope, validate the returned order and handle unavailable services.
- FR3 Review claims independently against citations. Recover on lack of
  progress without limiting productive searches. Distinguish model failures
  from abstentions. Recover available table text without fabricating cells.
- FR4 Persist resumable diagnostic predictions separately from user data.

## Success criteria

No cross-provider inference on NVIDIA, no unverified citations, no endless
empty searches, offline regression coverage and a report on every sampled
question including errors. Report regressions as well as gains.

## Assumptions

Reusing the development set limits conclusions. Cloud calls in validation
use only public inputs. Original papers, predictions and keys stay local.
