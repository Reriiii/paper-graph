//! Interactive topic graph, filters, link evidence, and manual edits.
use super::use_route_id;
use crate::{
    api::{
        graph::*,
        library::{get_paper, update_topic},
    },
    components::{
        graph_svg::{GraphSvg, Selection},
        icon::{Glyph, Icon},
    },
};
use domain::{
    dto::{ConnectionDetail, ConnectionEvidence, GraphEdge, GraphNode, GraphView},
    enums::{ConnectionKind, PaperStatus},
    error::AppError,
    ids::{ConnectionId, PaperId, TopicId},
};
use leptos::{html, prelude::*};
use std::collections::HashSet;

#[derive(Clone)]
enum Edit {
    Pin(PaperId, f64, f64),
    Unpin(PaperId),
    Threshold(f64),
    Save {
        existing: Option<ConnectionId>,
        from: PaperId,
        to: PaperId,
        label: String,
        note: Option<String>,
        directed: bool,
    },
    Delete(ConnectionId),
    Override(ConnectionId, Override),
}
impl Edit {
    async fn apply(self, topic: TopicId) -> Result<(), AppError> {
        match self {
            Self::Pin(id, x, y) => pin_node(topic, id, x, y).await,
            Self::Unpin(id) => unpin_node(topic, id).await,
            Self::Threshold(value) => update_topic(topic, None, None, Some(value)).await,
            Self::Save {
                existing: Some(id),
                label,
                note,
                directed,
                ..
            } => update_connection(id, label, note, directed).await,
            Self::Save {
                from,
                to,
                label,
                note,
                directed,
                ..
            } => add_connection(topic, from, to, label, note, directed)
                .await
                .map(|_| ()),
            Self::Delete(id) => delete_connection(id).await,
            Self::Override(id, action) => override_connection(id, action).await,
        }
    }
}

#[component]
pub(crate) fn GraphPage() -> impl IntoView {
    let route = use_route_id();
    view! {
        <section class="graph-page">
            <h2>"Graph"</h2>
            <For each=move||route.get() key=|id|*id let:id>
                <TopicGraph topic=TopicId::new(id)/>
            </For>
        </section>
    }
}

#[component]
fn TopicGraph(topic: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! {<p role="alert">"Graph unavailable."</p>}.into_any();
    }
    let filter = RwSignal::new(GraphFilter::default());
    let selected = RwSignal::new(None::<Selection>);
    let focus = RwSignal::new(None::<PaperId>);
    let change = Action::new(move |edit: &Edit| edit.clone().apply(topic));
    let edit = Callback::new(move |op| {
        change.dispatch(op);
    });
    let data = Resource::new_blocking(
        move || (filter.get(), change.version().get()),
        move |(filter, _)| async move {
            let graph = get_graph(topic, filter).await?;
            let hidden = suppressed_connections(topic).await?;
            Ok::<_, AppError>((graph, hidden))
        },
    );
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        if let Ok(timer) = set_interval_with_handle(
            move || {
                if data.with_untracked(|r|matches!(r,Some(Ok((g,_))) if g.nodes.iter().any(|n|n.status==PaperStatus::Processing))){
                data.refetch()
            }
            },
            std::time::Duration::from_secs(4),
        ) {
            on_cleanup(move || timer.clear());
        }
    });
    let kind = NodeRef::<html::Select>::new();
    let start = NodeRef::<html::Input>::new();
    let end = NodeRef::<html::Input>::new();
    let author = NodeRef::<html::Input>::new();
    view!{
        <details class="graph-options">
        <summary class="filter-summary"><Icon glyph=Glyph::Filter/>
            {move || filter.with(|f| if f.kinds.is_some() || f.year_range.is_some() || f.author.is_some() { "Filters applied" } else { "Filters" })}
        </summary>
        <form class="graph-filters" on:submit=move|event|{
            event.prevent_default();
            let (Some(kind),Some(start),Some(end),Some(author))=(kind.get(),start.get(),end.get(),author.get()) else{return};
            let (a,b)=(start.value().parse().ok(),end.value().parse().ok());
            selected.set(None);focus.set(None);
            filter.set(GraphFilter{
                kinds:kind.value().parse().ok().map(|kind|vec![kind]),
                year_range:(a.is_some()||b.is_some()).then_some((a.unwrap_or(i32::MIN),b.unwrap_or(i32::MAX))),
                author:Some(author.value()).filter(|s|!s.trim().is_empty()),
            });
        } on:reset=move|_|{filter.set(GraphFilter::default());selected.set(None);focus.set(None);}>
            <label>"Connection"<select node_ref=kind>
                <option value="">"All types"</option><option value="cites">"Cites"</option>
                <option value="similar">"Similar"</option><option value="manual">"Manual"</option>
            </select></label>
            <label>"From year"<input type="number" min="1000" max="9999" node_ref=start/></label>
            <label>"To year"<input type="number" min="1000" max="9999" node_ref=end/></label>
            <label>"Author"<input type="search" node_ref=author/></label>
            <button type="submit">"Apply"</button>
            <button type="reset">"Reset"</button>
        </form>
        </details>
        {move||change.value().get().and_then(Result::err).map(|err|view!{<p role="alert">{err.to_string()}</p>})}
        <Suspense fallback=||view!{<p>"Loading connections…"</p>}>
            {move||Suspend::new(async move{
                match data.await {
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                    Ok((graph,hidden))=>view!{<Explorer topic graph hidden selected focus edit/>}.into_any()
                }
            })}
        </Suspense>
    }.into_any()
}

#[component]
fn Explorer(
    topic: TopicId,
    graph: GraphView,
    hidden: Vec<GraphEdge>,
    selected: RwSignal<Option<Selection>>,
    focus: RwSignal<Option<PaperId>>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let threshold = RwSignal::new(graph.similarity_threshold);
    let pin = Callback::new(move |(id, x, y)| edit.run(Edit::Pin(id, x, y)));
    let hidden=hidden.into_iter().filter_map(|edge|{
        let a=graph.nodes.iter().find(|n|n.paper_id==edge.from)?;
        let b=graph.nodes.iter().find(|n|n.paper_id==edge.to)?;
        let label=format!("Restore {} · {} · {}",a.title,edge.label.as_str(),b.title);
        Some(view!{<button on:click=move|_|edit.run(Edit::Override(edge.id,Override::Restore))>{label}</button>})
    }).collect_view();
    let graph = StoredValue::new(graph);
    let visible = Memo::new(move |_| {
        let mut view = graph.get_value();
        if let Some(center) = focus.get() {
            view.edges.retain(|e| e.from == center || e.to == center);
            let neighbors: HashSet<_> = view.edges.iter().flat_map(|e| [e.from, e.to]).collect();
            view.nodes
                .retain(|n| n.paper_id == center || neighbors.contains(&n.paper_id));
        }
        view
    });
    view! {
        <div class="graph-tools">
            <label>"Similarity threshold "
                <input type="range" min="0" max="1" step="0.01" prop:value=move||threshold.get()
                    on:input=move|e|if let Ok(v)=event_target_value(&e).parse(){threshold.set(v)}
                    on:change=move|e|if let Ok(v)=event_target_value(&e).parse(){edit.run(Edit::Threshold(v))}/>
                <output>{move||format!(" {:.0}%",threshold.get()*100.)}</output>
            </label>
            <span class="graph-key"><svg aria-hidden="true" viewBox="0 0 24 12"><path d="M1 6h21m-5-5 5 5-5 5"/></svg>"Cites"</span>
            <span class="graph-key similar"><svg aria-hidden="true" viewBox="0 0 24 12"><path stroke-dasharray="6 4" d="M0 6h24"/></svg>"Similar"</span>
            <span class="graph-key manual"><svg aria-hidden="true" viewBox="0 0 24 12"><path d="M0 6h24"/></svg>"Manual"</span>
            <span class="graph-key cited-by" title="Circle size and number show how many papers in this view cite each paper">
                <svg aria-hidden="true" viewBox="0 0 24 12"><circle cx="5" cy="6" r="3"/><circle cx="17" cy="6" r="5.5"/></svg>
                "Cited by"
            </span>
            {move||focus.get().map(|_|view!{<button on:click=move|_|focus.set(None)>"Show all papers"</button>})}
        </div>
        <div class="graph-layout">
            <div>
                {move||{
                    let graph=visible.get();
                    if graph.nodes.is_empty(){return view!{<p>"No papers to show. Add a paper or reset the filters."</p>}.into_any()}
                    view!{
                        <p class="graph-count">{format!("{} {} · {} {}", graph.nodes.len(),
                            if graph.nodes.len()==1 {"paper"} else {"papers"}, graph.edges.len(),
                            if graph.edges.len()==1 {"connection"} else {"connections"})}</p>
                        {graph.edges.is_empty().then(||view!{<p>"No connections found. Select a paper to add a link."</p>})}
                        <GraphSvg graph selected pin/>
                    }.into_any()
                }}
                <details><summary>"Hidden and removed links"</summary>{hidden}</details>
            </div>
            <aside class="graph-panel" aria-label="Graph details">
                {move||{
                    let graph=visible.get();
                    match selected.get(){
                        Some(Selection::Paper(id)) if graph.nodes.iter().any(|n|n.paper_id==id)=>view!{
                            <PaperPanel topic id graph selected focus edit/>
                        }.into_any(),
                        Some(Selection::Edge(id)) if let Some(edge)=graph.edges.into_iter().find(|e|e.id==id)=>view!{
                            <EdgePanel edge selected edit/>
                        }.into_any(),
                        _=>view!{<p>"Select a paper or a connection to see details."</p>}.into_any(),
                    }
                }}
                <h3>"Most connected"</h3>
                <ol>{move||{
                    let mut nodes=visible.get().nodes;
                    nodes.sort_by_key(|n|std::cmp::Reverse(n.degree));
                    nodes.into_iter().take(5).map(|n|view!{
                        <li><button on:click=move|_|selected.set(Some(Selection::Paper(n.paper_id)))>
                            <span>{n.title}</span><span class="degree">{n.degree}</span>
                        </button></li>
                    }).collect_view()
                }}</ol>
            </aside>
        </div>
    }.into_any()
}

#[component]
fn PaperPanel(
    topic: TopicId,
    id: PaperId,
    graph: GraphView,
    selected: RwSignal<Option<Selection>>,
    focus: RwSignal<Option<PaperId>>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let detail = Resource::new(move || id, get_paper);
    let node = graph.nodes.iter().find(|n| n.paper_id == id);
    let pinned = node.is_some_and(|n| n.pinned);
    let title = node.map(|n| n.title.clone());
    let ready = node.is_some_and(|n| n.status == PaperStatus::Ready);
    let links=graph.edges.iter().filter(|e|e.from==id||e.to==id).filter_map(|e|{
        let other=graph.nodes.iter().find(|n|n.paper_id==if e.from==id{e.to}else{e.from})?;
        let arrow=if !e.directed{"↔"}else if e.from==id{"→"}else{"←"};
        let label=format!("{} {arrow} {}",e.label.as_str(),other.title);
        let link=e.id;
        Some(view!{<li><button on:click=move|_|selected.set(Some(Selection::Edge(link)))>{label}</button></li>})
    }).collect_view();
    view! {
        <h3>{title}</h3>
        <Suspense fallback=||view!{<p>"Loading metadata…"</p>}>
            {move||Suspend::new(async move{
                match detail.await{
                    Ok(p)=>view!{<p>{p.summary.authors.join(", ")}" "{p.summary.year}" · "{p.summary.status.as_str().replace('_'," ")}</p>}.into_any(),
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any()
                }
            })}
        </Suspense>
        <div class="graph-tools">
            <a href=format!("/papers/{id}")>"Open"</a>
            {ready.then(||view!{
                <a href=format!("/topics/{topic}/ask?paper={id}")>"Chat about this paper"</a>
                <a href=format!("/topics/{topic}/notes?paper={id}")>"Analyze"</a>
            })}
            <button on:click=move|_|focus.set(Some(id))>"Focus on neighbors"</button>
            {pinned.then(||view!{<button on:click=move|_|edit.run(Edit::Unpin(id))>"Unpin"</button>})}
        </div>
        <h4>"Connections"</h4><ul>{links}</ul>
        <ManualForm from=id targets=graph.nodes edit/>
    }
}

#[component]
fn ManualForm(
    from: PaperId,
    targets: Vec<GraphNode>,
    edit: Callback<Edit>,
    #[prop(optional)] existing: Option<GraphEdge>,
    #[prop(optional)] note: Option<String>,
) -> impl IntoView {
    let target = NodeRef::<html::Select>::new();
    let label = NodeRef::<html::Input>::new();
    let notes = NodeRef::<html::Input>::new();
    let directed = NodeRef::<html::Input>::new();
    let id = existing.as_ref().map(|e| e.id);
    let to = existing.as_ref().map(|e| e.to);
    let choices = targets
        .into_iter()
        .filter(|n| n.paper_id != from)
        .map(|n| view! {<option value=n.paper_id.to_string()>{n.title}</option>})
        .collect_view();
    view! {
        <form class="graph-edit" on:submit=move|e|{
            e.prevent_default();
            let Some(to)=to.or_else(||target.get()?.value().parse().ok()) else{return};
            let (Some(label),Some(notes),Some(directed))=(label.get(),notes.get(),directed.get()) else{return};
            edit.run(Edit::Save{existing:id,from,to,label:label.value(),note:Some(notes.value()).filter(|s|!s.trim().is_empty()),directed:directed.checked()});
        }>
            {id.is_none().then(||view!{<label>"Connect to"<select required node_ref=target><option value="">"Choose a paper"</option>{choices}</select></label>})}
            <label>"Label"<input node_ref=label required maxlength="80" value=existing.as_ref().map(|e|e.label.as_str().to_owned())/></label>
            <label>"Note (optional)"<input node_ref=notes value=note/></label>
            <label><input type="checkbox" node_ref=directed checked=existing.is_some_and(|e|e.directed)/>" Directed"</label>
            <button type="submit">{if id.is_some(){"Save changes"}else{"Add connection"}}</button>
        </form>
    }
}

#[component]
fn EdgePanel(
    edge: GraphEdge,
    selected: RwSignal<Option<Selection>>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let id = edge.id;
    let detail = Resource::new(move || id, get_connection);
    let manual = edge.kind == ConnectionKind::Manual;
    let heading = format!("{} · {}", edge.label.as_str(), edge.origin.as_str());
    let edge = StoredValue::new(edge);
    view! {
        <h3>{heading}</h3>
        <Suspense fallback=||view!{<p>"Loading evidence…"</p>}>
            {move||Suspend::new(async move{
                match detail.await{
                    Ok(data)=>view!{<Evidence data edge=edge.get_value() selected edit/>}.into_any(),
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                }
            })}
        </Suspense>
        {if manual{view!{<button on:click=move|_|edit.run(Edit::Delete(id))>"Delete connection"</button>}.into_any()}
        else{view!{
            <div class="graph-tools">
                <button on:click=move|_|edit.run(Edit::Override(id,Override::Hide))>"Hide"</button>
                <button on:click=move|_|edit.run(Edit::Override(id,Override::Remove))>"Remove"</button>
            </div>
        }.into_any()}}
    }
}

#[component]
fn Evidence(
    data: ConnectionDetail,
    edge: GraphEdge,
    selected: RwSignal<Option<Selection>>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let from = edge.from;
    let ids = data.papers.each_ref().map(|p| p.paper_id);
    let links=data.papers.into_iter().map(|p|view!{
        <li><button on:click=move|_|selected.set(Some(Selection::Paper(p.paper_id)))>{p.title}</button></li>
    }).collect_view();
    view! {
        <ol>{links}</ol>
        {match data.evidence{
            ConnectionEvidence::Manual{note}=>view!{<ManualForm from targets=vec![] edit existing=edge note=note.unwrap_or_default()/>}.into_any(),
            ConnectionEvidence::Similar{description,cited_passage_ids,score}=>view!{
                <p>{format!("{:.1}% similarity",score*100.)}</p>
                <p>{description.unwrap_or_else(||"A cited description is unavailable. Reopen the link to retry.".to_owned())}</p>
                {ids.into_iter().zip(cited_passage_ids).enumerate().map(|(i,(paper,passage))|view!{
                    <a href=format!("/papers/{paper}?passage={passage}")>{format!("Open S{} ",i+1)}</a>
                }).collect_view()}
            }.into_any(),
            ConnectionEvidence::Cites{reference_id,citing_sentence,citing_passage_id}=>{
                let paper=Resource::new(move||from,get_paper);
                view!{
                    <Suspense fallback=||view!{<p>"Loading reference…"</p>}>
                        {move||Suspend::new(async move{
                            let entry=paper.await.ok().and_then(|p|p.references.into_iter().find(|r|r.id==reference_id));
                            view!{<p>{entry.map(|r|r.raw_text).unwrap_or_else(||"Reference unavailable.".into())}</p>}
                        })}
                    </Suspense>
                    {citing_sentence.zip(citing_passage_id).map(|(text,id)|view!{
                        <blockquote>{text}</blockquote><a href=format!("/papers/{from}?passage={id}")>"Open citing passage"</a>
                    })}
                }.into_any()
            }
        }}
    }
}
