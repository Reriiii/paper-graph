# Implementation plan • Decision reviewer

## Constitution check before research
I Rust workspace only. II Retain validated citations and deep review for incomplete proposals.
III Bound review state and keep it separate from instructions. IV Offline fixture tests with
a replaceable model. V Reuse the existing NVIDIA transport. All pass.

## Technical context and scope
Implement a named boolean scoring interface in llm, separate from chat generation.
Use it for an opt-in review path in notebook and the public agentic_eval example.
Preserve Super for all open-ended generation. Separate diagnostics from web traffic.
No database or dependency changes.

## Constitution check after design
I–V pass. No new dependencies, unsafe code, external providers or exceptions.
Technical failures remain explicit. Existing validation and budget checks precede review.

## Verification
Check malformed provider output offline. Exercise a cited fixture with scripted reviews,
including escalation. Run the workspace gates and one 19-question paired evaluation.
Report missing results, provider failures and changes in Super call count independently.
