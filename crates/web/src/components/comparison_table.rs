//! Cited findings grouped by paper and aspect.

use domain::dto::{Cell, ComparisonTable};
use leptos::prelude::*;

use super::citation::Citations;

fn finding(cell: Cell, unavailable: &'static str) -> AnyView {
    match cell {
        Cell::Cited { text, citations } => {
            view! { <td>{text.clone()}<Citations citations claim=text/></td> }.into_any()
        }
        Cell::NotReported => view! { <td class="not-reported">{unavailable}</td> }.into_any(),
    }
}

/// Render a comparison with one column per chosen graph paper.
#[component]
pub(crate) fn GraphComparisonView(table: ComparisonTable) -> impl IntoView {
    let titles = table
        .rows
        .into_iter()
        .map(|paper| view! { <th scope="col">{paper.title}</th> })
        .collect_view();
    let mut columns: Vec<_> = table.cells.into_iter().map(Vec::into_iter).collect();
    let rows = table
        .cols
        .into_iter()
        .map(|aspect| {
            let cells = columns
                .iter_mut()
                .filter_map(Iterator::next)
                .map(|cell| finding(cell, "Evidence unavailable"))
                .collect_view();
            view! { <tr><th scope="row">{aspect}</th>{cells}</tr> }
        })
        .collect_view();
    view! {
        <div class="comparison-scroll" role="region" aria-label="Paper comparison" tabindex="0">
            <table><thead><tr><th scope="col">"Aspect"</th>{titles}</tr></thead><tbody>{rows}</tbody></table>
        </div>
    }
}

/// Render validated findings with separate passage controls inside each cell.
#[component]
pub(crate) fn ComparisonView(table: ComparisonTable) -> impl IntoView {
    let columns = table
        .cols
        .into_iter()
        .map(|aspect| view! { <th scope="col">{aspect}</th> })
        .collect_view();
    let rows = table
        .rows
        .into_iter()
        .zip(table.cells)
        .map(|(paper, cells)| {
            let findings = cells
                .into_iter()
                .map(|cell| finding(cell, "Not reported"))
                .collect_view();
            view! { <tr><th scope="row">{paper.title}</th>{findings}</tr> }
        })
        .collect_view();
    view! {
        {table.dropped_uncited_cells.then(|| view! {
            <p class="status-banner" role="status">
                "Some findings lacked valid citations. Those cells are marked “Not reported”."
            </p>
        })}
        <div class="comparison-scroll" role="region" aria-label="Paper comparison" tabindex="0">
            <table>
                <thead><tr><th scope="col">"Paper"</th>{columns}</tr></thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
}
