# Test evidence-based answers

Open Chat in a topic and select the papers to compare.

- Ask a yes/no question supported by a passage. The answer starts with the supported conclusion and a clickable citation.
- Ask two explicit questions in one turn, with evidence for only one. Chat returns the cited information and indicates incomplete coverage.
- Ask “How many more QA pairs does SnapNTell have compared to ViQuAE?” in a topic where the comparison table has indexed, labelled rows. Chat can calculate a difference from those rows and cite both operands. The PDF from the Release 2 pilot did not yield labelled rows. On that PDF, a safe outcome is evidence with a gap or a refusal.

Run the offline regression with `cargo test -p notebook --test grounding grounding_publishes`. The synthetic table fixture has QA-pair and unique-entity columns and expects a difference of 71,980. The fixture also asks for a count missing from both rows.
