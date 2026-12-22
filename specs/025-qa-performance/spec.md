# Faster, reliable cited answers
Branch 025-qa-performance · December 19, 2026

## User Scenarios & Testing

### US1 · Explain slow turns (P1)
A maintainer can tell whether an answer waited for retrieval, generation,
review or a retry. Concurrent users must never see one another's question
or evidence in performance records. Verify independent turns, failures
and cancellation with offline doubles.

### US2 · Reduce avoidable waits (P1)
A notebook owner can ask the same question again, change the paper scope
and get freshly verified citations. An unavailable auxiliary service must
leave time to use the remaining evidence. Test delays, overload, changed
scope, incomplete drafts and genuine missing evidence.

### US3 · Compare configurations (P2)
A maintainer can repeat the 43-question public diagnostic and distinguish
answer quality, missing predictions, abstentions and slow responses.

## Requirements
- FR1 Measure stage times, usage, backoff and time to first token where
  observable. Distinguish buffered responses from streaming.
- FR2 Retain the NVIDIA boundary, source selection, cancellation,
  independent review request, available tools, and citation checks.
  Never publish a draft or replay a cached answer.
- FR3 Reduce redundant work. Preserve productive investigation, respect
  service delays and allow explicit performance experiments.
- FR4 Compare against the same 43 IDs, report failures and keep raw
  predictions and credentials local.

## Success Criteria
Measure targets of 10 s median, 45 s p95, 90 s maximum and 99% completed
turns. Track answer F1 ≥62 and evidence F1 ≥59 on the development sample
before recommending a faster inference mode. Verify fewer remote calls
for repeated questions, no cross-scope hits and bounded optional waits
offline even when service capacity varies. Report any missed targets.

### US4 · Test adaptive verification
Compare the original adaptive run with an opt-in second variant. A
punctuation-only draft must not be published. A reviewer can flag a
missing part or conflict for the full reader to investigate, using the
same visible evidence, deadline and budget. Measure both modes on the
next seven papers in addition to the original development slice. Keep
the existing scorer comparable. Report evidence mapping limitations
separately. Web defaults and historical checkpoints stay unchanged.

## Assumptions
The 024 measurements used a different serving window. Reusing this set
limits conclusions. No new provider, public release or personal uploads.
