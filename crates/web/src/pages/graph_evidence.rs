//! Interactive evidence paths and comparisons within the topic graph.

use std::collections::BTreeMap;

use domain::{
    evidence_graph::{
        EvidenceGraph, EvidenceSource, ReportedResult, ResultComparison, ResultRelation,
    },
    ids::{PaperId, PassageId, TopicId},
};
use leptos::prelude::*;

use crate::api::graph::get_evidence_graph;

#[component]
pub(super) fn TopicEvidence(topic: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! { <p role="status">"Evidence unavailable."</p> }.into_any();
    }
    let draft = RwSignal::new(String::new());
    let query = RwSignal::new(String::new());
    let data = Resource::new_blocking(
        move || query.get(),
        move |text| async move { get_evidence_graph(topic, Some(text)).await },
    );
    view! {
        <section class="evidence-graph" aria-label="Topic evidence graph">
            <form class="evidence-filters" on:submit=move |event| {
                event.prevent_default();
                let next = draft.get_untracked().trim().to_owned();
                if query.get_untracked() == next { data.refetch(); } else { query.set(next); }
            }>
                <label>"Evidence search"
                    <input type="search" maxlength="1000" placeholder="Dataset, metric, or finding"
                        prop:value=move || draft.get()
                        on:input=move |event| draft.set(event_target_value(&event))/>
                </label>
                <button type="submit">"Search"</button>
                <button type="button" hidden=move || query.get().is_empty() on:click=move |_| {
                    draft.set(String::new());
                    query.set(String::new());
                }>"Clear search"</button>
            </form>
            <Suspense fallback=|| view! { <p role="status">"Loading evidence…"</p> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(graph) if graph.sources.is_empty() => view! {
                            <p role="status">
                                {if query.get_untracked().is_empty() {
                                    "No cited passages or labelled results yet. Search the topic’s indexed text to find evidence."
                                } else { "No indexed evidence matched those terms." }}
                            </p>
                        }.into_any(),
                        Ok(graph) => view! { <EvidenceConnections graph/> }.into_any(),
                        Err(error) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
                    }
                })}
            </Suspense>
        </section>
    }.into_any()
}

#[derive(Clone, Default)]
struct EvidenceFilter {
    paper: Option<PaperId>,
    dataset: Option<String>,
    metric: Option<String>,
}

impl EvidenceFilter {
    fn matches(&self, result: &ReportedResult) -> bool {
        self.dataset
            .as_ref()
            .is_none_or(|value| value.eq_ignore_ascii_case(&result.dataset))
            && self
                .metric
                .as_ref()
                .is_none_or(|value| value.eq_ignore_ascii_case(&result.metric))
    }
}

#[component]
fn EvidenceConnections(graph: EvidenceGraph) -> impl IntoView {
    let graph = StoredValue::new(graph);
    let selection = RwSignal::new(None::<PassageId>);
    let filter = RwSignal::new(EvidenceFilter::default());
    view! {
        <div class="evidence-graph-layout">
            <section aria-label="Evidence connections">
                <div class="evidence-graph-heading">
                    <h3>"Evidence connections"</h3>
                    <button type="button" hidden=move || filter.with(|filter|
                        filter.paper.is_none() && filter.dataset.is_none() && filter.metric.is_none())
                        on:click=move |_| { filter.set(EvidenceFilter::default()); selection.set(None); }>
                        "Clear filters"
                    </button>
                </div>
                <div class="evidence-path evidence-path-head" aria-hidden="true">
                    <span>"Paper"</span><span>"Source passage"</span><span>"Dataset and metric"</span>
                </div>
                {graph.with_value(|graph| graph.sources.iter().map(|source| {
                    let results = graph.results.iter().filter(|result| result.source == source.passage).cloned().collect();
                    view! { <EvidencePath source=source.clone() results selection filter_signal=filter/> }
                }).collect_view())}
                {graph.with_value(|graph| graph.limited).then(|| view! {
                    <p class="evidence-limit">"Showing a limited set of evidence. Search for a dataset or metric to narrow it."</p>
                })}
            </section>
            <aside class="evidence-inspector" aria-label="Source details">
                {move || {
                    let active = selection.get();
                    let source = graph.with_value(|graph| graph.sources.iter()
                        .find(|source| Some(source.passage) == active).cloned());
                    match source {
                        Some(source) => view! {
                            <h3>{source.title.clone()}</h3>
                            <SourceLinks source=source.clone()/>
                            <blockquote>{source.excerpt}</blockquote>
                        }.into_any(),
                        None => view! { <p>"Select a source passage to inspect it."</p> }.into_any(),
                    }
                }}
            </aside>
        </div>
        <section class="evidence-comparisons" aria-label="Cross-paper results">
            <h3>"Cross-paper results"</h3>
            {move || graph.with_value(|graph| {
                let current = filter.get();
                let sources: BTreeMap<_, _> = graph.sources.iter().map(|row| (row.passage, row)).collect();
                let comparisons = graph.comparisons.iter().filter_map(|comparison| {
                    let left = sources.get(&comparison.left.source)?;
                    let right = sources.get(&comparison.right.source)?;
                    if !current.matches(&comparison.left)
                        || current.paper.is_some_and(|paper| left.paper != paper && right.paper != paper) {
                        return None;
                    }
                    Some(view! { <ComparisonRow comparison=comparison.clone() left=(*left).clone() right=(*right).clone()/> })
                }).collect::<Vec<_>>();
                if comparisons.is_empty() {
                    view! { <p>"No cross-paper results share a labelled dataset and metric in this view."</p> }.into_any()
                } else {
                    view! {
                        <div class="comparison-scroll" tabindex="0" role="region" aria-label="Cross-paper comparison table">
                            <table class="evidence-table">
                                <thead><tr><th scope="col">"Dataset and metric"</th><th scope="col">"First report"</th>
                                    <th scope="col">"Second report"</th><th scope="col">"Relationship"</th></tr></thead>
                                <tbody>{comparisons.into_iter().collect_view()}</tbody>
                            </table>
                        </div>
                    }.into_any()
                }
            })}
        </section>
    }
}

#[component]
fn EvidencePath(
    source: EvidenceSource,
    results: Vec<ReportedResult>,
    selection: RwSignal<Option<PassageId>>,
    filter_signal: RwSignal<EvidenceFilter>,
) -> impl IntoView {
    let paper = source.paper;
    let id = source.passage;
    let page = page_label(&source);
    let kind = if results.is_empty() {
        "Passage"
    } else {
        "Result"
    };
    let matches = StoredValue::new(results.clone());
    let tags = results.into_iter().map(|result| {
        let dataset = StoredValue::new(result.dataset.clone());
        let metric = StoredValue::new(result.metric.clone());
        let value = result.value.clone();
        view! {
            <div class="evidence-metric" hidden=move || filter_signal.with(|f| !f.matches(&result))>
                <button type="button" aria-pressed=move || filter_signal.with(|f| selected_label(&f.dataset, &dataset.get_value()).to_string())
                    on:click=move |_| {
                        filter_signal.update(|f| toggle_label(&mut f.dataset, dataset.get_value()));
                        selection.set(None);
                    }>
                    {dataset.get_value()}
                </button>
                <button type="button" aria-pressed=move || filter_signal.with(|f| selected_label(&f.metric, &metric.get_value()).to_string())
                    on:click=move |_| {
                        filter_signal.update(|f| toggle_label(&mut f.metric, metric.get_value()));
                        selection.set(None);
                    }>
                    {metric.get_value()}
                </button>
                <span>{value}</span>
            </div>
        }
    }).collect_view();
    view! {
        <div class="evidence-path" hidden=move || filter_signal.with(|f| {
            f.paper.is_some_and(|active| active != paper)
                || ((f.dataset.is_some() || f.metric.is_some())
                    && !matches.with_value(|results| results.iter().any(|result| f.matches(result))))
        })>
            <button type="button" class="evidence-node paper-node"
                aria-pressed=move || filter_signal.with(|f| (f.paper == Some(paper)).to_string())
                on:click=move |_| {
                    filter_signal.update(|f| toggle(&mut f.paper, paper));
                    selection.set(None);
                }>{source.title}</button>
            <button type="button" class="evidence-node passage-node"
                aria-pressed=move || (selection.get() == Some(id)).to_string()
                on:click=move |_| selection.update(|current| toggle(current, id))>
                {format!("{kind} · {page}")}
            </button>
            <div class="evidence-tags">{tags}</div>
        </div>
    }
}

fn toggle<T: Eq>(current: &mut Option<T>, value: T) {
    *current = if current.as_ref() == Some(&value) {
        None
    } else {
        Some(value)
    };
}

fn selected_label(current: &Option<String>, value: &str) -> bool {
    current
        .as_ref()
        .is_some_and(|active| active.eq_ignore_ascii_case(value))
}

fn toggle_label(current: &mut Option<String>, value: String) {
    *current = (!selected_label(current, &value)).then_some(value);
}

fn page_label(source: &EvidenceSource) -> String {
    if source.first_page == source.last_page {
        format!("p. {}", source.first_page)
    } else {
        format!("pp. {}–{}", source.first_page, source.last_page)
    }
}

#[component]
fn SourceLinks(source: EvidenceSource) -> impl IntoView {
    let page = page_label(&source);
    let paper = source.paper;
    view! {
        <div class="evidence-source-links">
            <a href=format!("/papers/{paper}?passage={}", source.passage)>{format!("Open passage · {page}")}</a>
            {source.has_pdf.then(|| view! {
                <a href=format!("/files/{paper}.pdf#page={}", source.first_page)
                    target="_blank" rel="noopener noreferrer">"Original PDF"</a>
            })}
        </div>
    }
}

#[component]
fn ComparisonRow(
    comparison: ResultComparison,
    left: EvidenceSource,
    right: EvidenceSource,
) -> impl IntoView {
    let relationship = match comparison.relation {
        ResultRelation::SameValue => "Matching reported value",
        ResultRelation::DifferentValues => "Different reported values",
        ResultRelation::DifferentConditions => "Different conditions",
        ResultRelation::IncompleteContext => "Comparison context incomplete",
        ResultRelation::DifferentMethods => "Different methods",
    };
    view! {
        <tr>
            <th scope="row">{comparison.left.dataset.clone()}<span>{comparison.left.metric.clone()}</span></th>
            <td><ResultCell result=comparison.left source=left/></td>
            <td><ResultCell result=comparison.right source=right/></td>
            <td>{relationship}</td>
        </tr>
    }
}

#[component]
fn ResultCell(result: ReportedResult, source: EvidenceSource) -> impl IntoView {
    let conditions = result
        .conditions
        .into_iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join(" · ");
    view! {
        <strong>{result.value}</strong>
        <span>{source.title.clone()}</span>
        {result.method.map(|method| view! { <span>{method}</span> })}
        {(!conditions.is_empty()).then(|| view! { <span>{conditions}</span> })}
        <SourceLinks source/>
    }
}
