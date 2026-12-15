# Inspect topic evidence

Open a topic and choose **Graph → Evidence**. The initial view shows cited passages from saved answers and labelled results from indexed papers.

- Search for a metric or a short phrase such as `nesting depth` to find additional passages in the topic. Searches operate on indexed text.
- Select a paper, dataset, or metric to narrow the connections. Select a passage to inspect its excerpt and open it in the Paper view. When the PDF is available, **Original PDF** opens the cited page.
- In **Cross-paper results**, both reports have their own source link. Matching or differing values require a shared dataset, metric, unit, method, and matching explicit conditions. The other labels describe different conditions, different methods, or incomplete comparison context.

Rows without explicit dataset or metric associations stay available as passages. Older documents can be reprocessed to pick up newer extraction improvements. The evidence view uses the current topic index and makes no model calls.

For offline coverage, run `cargo test -p graph --test results` and `cargo test -p paper-graph --features ssr --test graph`.
