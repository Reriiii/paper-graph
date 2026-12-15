# Adaptive Evidence Retrieval and Evaluation

## User stories

1. A researcher asking a compound question in Chat gets evidence addressing each explicit part, within the selected topic and paper scope. Existing named-paper comparisons retain their source coverage and numerical checks.
2. A researcher gets one targeted recovery attempt when initial evidence is weak or the model reports that it cannot answer. A response with insufficient support still returns the existing refusal. More context must retain clickable passage-level citations.
3. An evaluator can export a concise Boolean answer and align citations with the claim they follow. Original responses, benchmark inputs, and scores remain reproducible.

## Acceptance criteria

- Compound retrieval fuses bounded hybrid candidates and favors passages that mention query terms and cover different clauses. Neighbors remain individually cited and are selected from eligible sources only.
- At most one recovery round changes the evidence supplied to Chat. It must not relax topic, selected-paper scope, citation checking, or relevance thresholds. Recovery uses only user query terms and indexed text.
- Record evidence counts, retrieval rounds and recovery reasons without logging question or source text.
- Regression tests cover compound questions, contextual evidence, scope, refusal and citation placement. Benchmark reports distinguish answer normalization from changes to retrieval.
