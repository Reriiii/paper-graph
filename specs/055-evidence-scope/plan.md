# Plan · 055 Evidence scope

## Technical context
Rust 2024, existing notebook crate. Interactive Ask and QASPER Chat share investigate. Ordinary Ask uses supports_draft. Source paragraphs, first-window selection and generated proposals already carry stable excerpt IDs. No new services, dependency, model, UI configuration, permissions or storage.

## Constitution check before research
I Rust only. II Keep both local and model verification. III Source data stays in authorized excerpts with checked IDs and bounded windows. IV Add offline failing regressions for both stories. V Share the relation policy and reuse the existing loop. All pass.

## Design and structure
US1 Put the binary scope predicate in notebook alongside the existing negative check. Apply it to the actual cited quote in ask/review.rs and each eligible proof in agent/evidence.rs. Guide both roles to verify the condition. Keep the JSON contract. Test exact citations, no evidence, unrelated clauses and a permissive reviewer.
US2 Extend recovery on first clean abstention in agent.rs. Prefer existing list leads, then look for informative matching unseen text in the full authorized snapshot. Keep grouped rows intact. Stop when no lead, partial scope, second refusal or rejected review. Add diagnostic reasons. Measure missed and recovered evidence independently of model correctness.

## Constitution check after design
I–V pass. Inference stays behind existing traits and uses the same budget checks. Tests use synthetic fixtures. No unsafe code, new persistence or dependency exception.
