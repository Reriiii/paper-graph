# Plan 057

## Summary and technical context
Change the Rust notebook agent and its tests. Reuse stored excerpts, checked IDs, prompts, existing review decisions and single repair slot. No new dependencies or storage.

## Constitution check before research
I Rust only. II Per-claim excerpt validation. III Bound source handling and keep text out of instructions. IV Add deterministic failing fixtures first. V Use the existing pipeline. All pass.

## Structure
US1 Detect list intent and prioritize detailed passages using lexical overlap, structure and enumerative cues in the complete selected paper. Preserve original IDs. US2 Check illustrative evidence before publishing. Ask the reader to resolve omissions and require reviewer coverage of all requested axes. Keep prior approval paths for other questions. Test under crates/notebook/tests/grounding and record results here.

## Constitution check after design
I–V pass. No new network destination, data scope, unsafe code, provider budget or persistence.
