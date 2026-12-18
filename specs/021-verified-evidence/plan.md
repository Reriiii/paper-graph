# Implementation plan

## Constitution check before research and after design
I Existing Rust code and standard library only. II Reorder only admitted passages.
Revalidate recovered claims against current source IDs. III Bound input scans, keep
prompts delimited and drafts private. IV Add red fixtures before implementation
and compare paired runs. V Keep logic in notebook alongside AnswerSources. All
checks pass at both stages. No new dependencies, APIs, storage or exceptions.

## Design
1. Rank the existing prompt-sized prefix before assigning markers in ask.rs. Preserve
stable ties and skip comparisons, follow-up context and multipart recovery.
2. Use question constraints in validate.rs to check explicit role assignments and
numeric bounds. For supported short names prefer the actual assignment over a list.
3. Allow narrowly shaped draft repairs only after failed normal validation.
Keep the same source, unit, and subject. Reject ambiguity and refusals.
4. Run paired local inference, frozen replies and offline gates. Record outcomes.

## Extension after paired verification
The table header was outside the original set even though the top row was correct.
Fetch at most one scoped overlapping predecessor using the existing ready-source
filter. Admit it within the existing budget only for a verified calculation. Require
same-paper and same-page continuity, check shared text and cite both passages.
Principles I–V still pass with the same dependencies and prompt limits.
