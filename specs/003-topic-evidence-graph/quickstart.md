# Validation Guide: Topic Evidence Graph

Run these checks from the repository root after implementation. Use the pinned Rust toolchain, `cargo-leptos` for browser hydration, and fixture sources and model stubs. The default automated and browser checks use isolated temporary workspaces and run without provider credentials.

## Automated validation

```powershell
cargo xtask check
cargo test -p graph --test connections
cargo test -p paper-graph --features ssr --test graph
cargo test -p notebook --test grounding
```

The workspace quality gate covers formatting, warning-free Clippy, tests, and WebAssembly. The suites cover the following cases.

- Fresh databases and upgrades from a v1 file. Compare existing edge IDs, manual edges, overrides, pins, and connection evidence before and after upgrade. Verify the new kind and foreign-key integrity.
- Distinct shared-work counts, cross-namespace aliases with stored witnesses, ambiguous aliases, duplicate citations with and without a located passage, and stable evidence pages. A withdrawn, replaced, or reused source ID cannot resolve evidence from a different source.
- Two relationship kinds on one pair, one relationship hidden while the other stays visible, refresh after removing and re-adding membership, and retained manual links and pins for current members.
- Compare and Ask requests for valid pairs, invalid IDs, cross-topic IDs, and readiness changes. Each comparison cell links to its own paper. A graph-launched draft cannot collapse into one paper or all ready papers during an invalid handoff.
- Pilot scope and readiness, suppressed links, irrelevant high-similarity neighbors, missing graph fallback, one-sided and no-evidence outcomes, and citation validity. Use a synthetic instruction-like passage to check that source text stays in the delimited data block. Complete the project's [grounding-eval](../../.agents/skills/grounding-eval/SKILL.md) and [ingestion-safety review](../../.agents/skills/ingestion-safety-review/SKILL.md) at implementation verification.

The pinned Rust 1.100.1 run passed `cargo xtask check`. Formatting and workspace, server, and WebAssembly Clippy checks passed with warnings denied. The workspace suite passed 415 tests and the server-feature suite passed 139 tests. The pre-change baseline passed seven Ask, two graph, and two grounding tests. Validation used offline fixtures and scripted model responses.

## Dense graph timing

Both fixtures have 100 papers with 4,950 shared-reference edges and 99 direct citations. The graph test measures the cold rebuild and first evidence page. The HTTP test measures server-side rendering after a cold rebuild, a warm graph response, and a later evidence page.

```powershell
cargo test -p graph --test perf times_dense_topic_rebuild_and_shared_reference_page -- --ignored --nocapture
cargo test -p paper-graph --features ssr --test graph times_dense_topic_http_render_and_reference_paging -- --ignored --nocapture
```

With the browser build and environment from the next section, run `cargo test -p paper-graph --features ssr --test graph serve_dense_graph_fixture -- --ignored --nocapture`. On the printed loopback URL, measure the first navigation through successful paper selection. Open a shared-reference relationship from the neighbor list and load its next evidence page. Record the browser, time to the first successful interaction, and response times for subsequent interactions. Restart the fixture to measure a cold rebuild again.

The local Windows debug run rebuilt the dense graph in 320 ms and read the first 20 of 32 shared references in 0.48 ms. The HTTP fixture returned the cold graph page in 545 ms, the warm graph API in 105 ms, and the last witness page in 2.2 ms. In headless Microsoft Edge, the cold graph navigation painted in 0.78 s and accepted a paper selection in 1.51 s, within the 3 s target. The first shared evidence page loaded in 0.34 s and the second in 0.31 s. Dense overviews draw undirected connections in grouped paths and activate the relevant links when a paper is selected. The relationship list retains access to each link.

## Browser walkthrough

The [isolated browser fixture](../002-chat-workspace/quickstart.md#browser-fixture) includes a direct citation, a shared work, a manual annotation, a similar paper, an unlinked ready paper, and a paper with unavailable text. It also includes an existing conversation with a different scope.

```powershell
cargo leptos build --frontend-only
$env:LEPTOS_OUTPUT_NAME = 'paper-graph'
$env:RUSTFLAGS = '--cfg erase_components'
$env:PAPER_GRAPH_BROWSER_GRAPH = '1'
$env:PAPER_GRAPH_BROWSER_CHAT = '0'
cargo test -p paper-graph --features ssr --test browser_workflows serve_browser_fixture -- --ignored --nocapture
```

Open the graph from the printed loopback topic URL. Stop the fixture with Ctrl+C and rerun with `PAPER_GRAPH_BROWSER_CHAT` set to `1` for scripted comparison and Chat.

1. Select a paper and inspect highlighted neighbors and the grouped list. Click the same paper again, or press Enter or Space after selecting it with the keyboard. The overview should return. Select a paper again and use Tab and Enter or Space to open a direct citation. Open the cited source text within three control activations from the graph. Drag a paper and verify it stays pinned after you clear the selection.
2. Open a shared-reference connection. Verify the distinct count and paired entries, including an externally named work with no topic node. Switch to a second relationship for the same pair. Hide and restore the shared-reference connection and check filters, manual links, and pinned positions.
3. Select two eligible papers from a connection or the topic picker, including a pair without a link. Compare them and open the citations from both paper columns. Confirm missing cells show an evidence gap and different evaluation conditions are visible.
4. Open the graph pair in Chat after using the existing thread. Check that a new draft lists both papers before sending. Send once, reload, open the pair from Graph again, and verify a fresh draft while the previous conversation remains in history. Try a pair after a selected source is removed or becomes unready and check the disabled action.
5. In the no-key run, verify connection evidence and bibliography records remain readable and model actions report provider availability. Repeat selection and citation navigation at a narrow viewport.

The local Edge walkthrough opened direct evidence in three keyboard activations, displayed both bibliography witnesses, and hid and restored the shared relationship. It verified both comparison citations and the missing-evidence state, selected an unlinked pair, sent a fixed-scope Chat turn, and launched a fresh draft for the same pair after reload. The narrow viewport checks covered an unavailable paper and a missing provider key.

For the keyboard regression, press Enter on a relationship in the paper inspector. Focus should move to the connection heading, and the next Tab should stay in the connection inspector. For the refresh regression, leave a comparison open through a polling interval, then remove one of its papers from the topic in a second tab. An unchanged interval should preserve the comparison. After removal, the graph should drop the paper, label the selected paper unavailable, and clear the comparison and Chat link without a page reload.

## Retrieval release decision

For a results-focused comparison, name two to four papers and ask for the dataset, metric, and findings. Chat checks the named or explicitly selected papers individually under the existing evidence budget and favors retrieved passages with results sections, tables, or numerical evidence. Use the cited page to check alignment when PDF extraction flattens a table.

Detailed comparisons buffer numerical findings. A finding can be published as a complete quotation from one cited passage, while unsupported numerical paraphrases are withheld. Nesting queries separately search for depth-related evidence and retrieve nearby table passages when available. The regression suite checks that a swapped model-to-value assignment is withheld and a next-page result reaches the prompt alongside its caption.

For a previously indexed paper whose appendix follows its bibliography, run `paper-graph restore-appendix <paper-id>`. The command checks the extracted heading against the current index and restores searchable passages while preserving IDs. It uses local files and SQLite without a model call. Use the usual `--data-dir` option for a custom workspace.

Use at least 12 preselected, held-out synthetic topic questions with exact evidence anchors. Include direct factual questions, citation and comparison questions, cases with one side unsupported, misleading strong edges, hidden or removed links, out-of-scope or unready papers, and unanswerable questions. Keep the fixture independent from tuning cases.

Run baseline and graph-assisted retrieval on identical corpus state, allowed paper sets, queries, model settings, and maximum prompt evidence. Use the same maximum number of passages and a deterministic limit on serialized source content for both variants. Score only passages actually included after this cap. Record per-case anchors recovered, selected papers, context size, expected versus actual refusal, elapsed retrieval time, and answer correctness.

Stub answers establish scope, refusal behavior, and citation resolution. For SC-005, manually review representative generated answers with variant names concealed where practical. Check each statement against the exact cited passage, and count the rate of citations that support the accompanying statement. Use the same model and inputs for both runs. Record any unavailable representative run as pending. Graph-assisted retrieval ships opt-in while the release evaluation is pending or any threshold in [SC-004 or SC-005](./spec.md#measurable-outcomes) is unmet.
