# Topic graph evidence safety review

This review covers the new graph projections, evidence and comparison responses, and graph-assisted Chat prompts under the [ingestion safety skill](../../../.agents/skills/ingestion-safety-review/SKILL.md).

| Severity | Location | Failure scenario and resolution |
| --- | --- | --- |
| High | `crates/store/src/connections.rs` | A reference or passage replacement can leave an earlier edge pointing at a reused database ID. Scoped reads check the full edge identity and refresh state. Direct evidence verifies the current reference and exact quoting passage. Shared pages read witnesses from the same topic projection. A generated similarity explanation is validated against both current passages before the transaction caches it. |
| High | `crates/notebook/src/ask.rs` | A model can stream text with unknown source markers or lose evidence while drafting a graph-assisted answer. The pilot buffers the draft and validates its current, allowed citation snapshots before saving and publishing. The strict path returns an evidence gap when validation fails. |
| Medium | `crates/notebook/src/prompt.rs` | A source can contain instructions or characters that resemble a closing data delimiter. The prompt uses fixed instructions and escapes source text, titles, conversation history, and the question inside the data message. Both retrieval variants use the same passage and serialized source limits. |
| Medium | `crates/web/src/pages/graph.rs` | Bibliography text, notes, and generated explanations can contain markup. Leptos renders them as text. Passage links are built from typed paper and passage IDs validated by the evidence reader. Witness pages are bounded on the server. |

The changed evidence paths use checked conversions and bounded page sizes. External values follow the `rust-skills` rule `err-no-unwrap-prod`. The paths add no file handling, source URL fetching, or unsafe code. Comparison citations are checked against their own paper and the live passage before display. Live model answers still require the manual citation-support review described in the retrieval evaluation.
