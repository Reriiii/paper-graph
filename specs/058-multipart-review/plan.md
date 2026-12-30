# Plan 058

Use the existing bounded retrieval splitter, the interactive notebook proposal, inline citation checks and the current typed reviewer. Give each explicit part one separately cited answer. Pass the ordered question parts in the user packet. The reviewer maps parts to distinct claims. Reject incomplete or invalid mappings. Correct once within the existing two reads.

## Constitution checks before and after design
I Rust workspace only. II Preserve local claim checks and reviewer veto. III No untrusted instructions, new providers, persistence or unchecked indices. IV Reproduce with fixtures first. V Reuse the shared parser and existing review call. No new dependencies.

## Scope
crates/search/src/hybrid, crates/notebook/src/agent, crates/notebook/tests/grounding. No public HTTP changes. Keep one-part and experimental flows intact.

For multi-part model lists, reserve some of 057's existing priority slots for first-person method descriptions. Include the section title when matching the requested object. Keep the 32-excerpt window, grouping and IDs. Test against repeated summaries hiding two methods.

The live diagnostic exposed a parenthetical detail borrowed from an uncited passage. Check literal phrases inside parentheses against each claim's own excerpts and recover the relevant passage within the existing repair limit. Never add a citation automatically.
