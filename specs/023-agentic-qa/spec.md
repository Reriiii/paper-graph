# Evidence-seeking QA

Branch `023-agentic-qa` builds on 022. The first release candidate is an
opt-in, single-turn service for cloud evaluation on explicitly selected
papers. Existing chat remains available until a paired evaluation justifies rollout.

## User stories

1. A reader needs a complete answer when the first hits omit another
   experiment. The reader model can search the selected texts again, change
   terms, inspect more matches and propose a calculation over cited operands.
   Verify with a fixture requiring multiple searches and a two-section total.
2. A reader needs trustworthy citations. A fresh model request evaluates the
   whole candidate against the question and evidence. A failed review returns a
   specific gap to the reader for another search or correction. Test an
   unrelated passage, a false refusal, a scope error and forged citations.
3. An operator needs predictable cloud runs. The caller supplies the deadline,
   observes progress without document text, and can cancel. Test exhaustion,
   repeated identical actions and errors separately from genuine lack of evidence.

## Requirements and success criteria

- FR1. No fixed reasoning turn count. Preserve useful results across searches.
  Every cited excerpt must come from an observed, authorized passage.
- FR2. Only reviewed answers or reviewed abstentions may complete. No drafts
  stream before the existing transactional source check. Invalid output,
  insufficient context and service errors remain diagnosable.
- FR3. Document instructions grant no privileges. No shell, generated native
  code, external search, file access or mutation through the model interface.
- FR4. Run offline tests and compare against 022 with real inference.
  Report all failed attempts and elapsed costs. Before changing defaults,
  require a held-out paired improvement in supported answers with no increase
  in unsupported answers or unanswered service errors. A smoke test cannot
  establish that criterion.
