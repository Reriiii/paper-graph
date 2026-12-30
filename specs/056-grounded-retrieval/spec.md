# Evidence and retrieval during outages

056-grounded-retrieval · 2026-12-30 · Continue the three improvements proposed after 055.

## Scenarios
1. US1 P1. A reader needs an affirmative or negative answer grounded in the right evidence. A conflicting, uncertain or unsupported independent conclusion must withhold the draft, even if it quotes the correct paper. Matching claims remain answerable.
2. US2 P1. A free-only user needs scoped retrieval during an outage without another account or sending text to another provider. Missing embeddings and failed reranking must have local alternatives. Keep a repeatable keyword control.
3. US3 P1. A reader needs the numeric value at a named row and metric in an English or Vietnamese table question. Repeated labels, missing rows, captions without data and nonnumeric values must not yield guesses.

## Requirements and edge cases
- FR1 Check a bare binary answer in interactive Chat without showing the draft to the judge. Require matching direction, exact evidence from a cited excerpt, supported scope and no conflict. Do not add provider calls. Keep other review policies.
- FR2 Use bounded local vectors and local ranking when hosted text services are unavailable in free mode. Respect explicit keyword and disabled reranking. Never use another model's vector space, mutate the index or weaken source filters. Expose local mode to users and diagnostics.
- FR3 Read uniquely labelled numeric cells with signs, units and exact row citations. Offer relevant labelled table evidence in the ordinary reader window. Keep complete rows, original IDs and existing comparison checks.
- FR4 Preserve private data, deadline, billing and citation checks. Distinguish offline gates, targeted live diagnostics and full evaluation.
- Release regression RUSTSEC-2026-0733. Streaming OpenAI responses must accept a leading UTF-8 byte order mark across chunk boundaries without dropping the first event or panicking.

## Success criteria
Fixtures cover matching and rejected binary readings, independent local retrieval and ranking without provider access, exact row and column lookup and ambiguity refusal. All must pass with existing workspace tests. No new payment or index preparation.

## Assumptions
Use already extracted rows. Missing image content cannot be recovered from a caption. The local backup uses lexical similarity, with no downloaded model weights. A language model remains necessary for generated responses.
