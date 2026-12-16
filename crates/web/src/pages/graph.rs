//! Interactive topic graph, filters, link evidence, and manual edits.
use super::use_route_id;
use crate::{
    api::{
        graph::*,
        library::{PaperFilter, get_paper, list_papers, update_topic},
        notes::compare_papers,
    },
    components::{
        comparison_table::GraphComparisonView,
        graph_svg::{GraphSvg, Selection},
        icon::{Glyph, Icon},
    },
};
use domain::{
    dto::{
        ConnectionDetail, ConnectionEvidence, GraphEdge, GraphEdgeIdentity, GraphNode, GraphView,
        PaperRef,
    },
    enums::{ConnectionKind, PaperStatus},
    error::AppError,
    ids::{ConnectionId, PaperId, TopicId},
};
use leptos::{html, prelude::*};
use leptos_router::hooks::use_query_map;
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
    let query = use_query_map();
    let evidence =
        Memo::new(move |_| query.with(|query| query.get_str("view") == Some("evidence")));
    view! {
        <section class="graph-page">
            <h2>"Graph"</h2>
            <For each=move||route.get() key=|id|*id let:id>
                <nav class="graph-views" aria-label="Graph views">
                    <a href=format!("/topics/{id}/graph") aria-current=move || (!evidence.get()).then_some("page")>"Paper connections"</a>
                    <a href=format!("/topics/{id}/graph?view=evidence") aria-current=move || evidence.get().then_some("page")>"Evidence"</a>
                </nav>
                {move || if evidence.get() {
                    view! { <super::graph_evidence::TopicEvidence topic=TopicId::new(id)/> }.into_any()
                } else {
                    view! { <TopicGraph topic=TopicId::new(id)/> }.into_any()
                }}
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
    let pair = RwSignal::new([None::<PaperId>; 2]);
    let candidates = Resource::new_blocking(|| (), move |()| graph_comparison_candidates(topic));
    let change = Action::new(move |edit: &Edit| edit.clone().apply(topic));
    let edit = Callback::new(move |op| {
        change.dispatch(op);
    });
    let data = Resource::new_blocking(
        move || (filter.get(), change.version().get()),
        move |(filter, _)| async move {
            let papers = list_papers(topic, PaperFilter::default()).await?;
            let graph = get_graph(topic, filter).await?;
            let hidden = suppressed_connections(topic).await?;
            Ok::<_, AppError>((graph, hidden, papers))
        },
    );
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
                <option value="shared_references">"Shared references"</option>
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
                    Ok((graph,hidden,_papers))=>{
                        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
                        watch_graph_papers(topic, _papers, move || {
                            candidates.refetch();
                            data.refetch();
                        });
                        view!{<Explorer topic graph hidden selected focus pair edit/>}.into_any()
                    }
                }
            })}
        </Suspense>
        <Suspense fallback=||view!{<p>"Loading papers for comparison…"</p>}>
            {move||Suspend::new(async move{
                match candidates.await{
                    Ok(candidates)=>view!{<ComparePanel topic pair candidates/>}.into_any(),
                    Err(error)=>view!{<p role="alert">{error.to_string()}</p>}.into_any(),
                }
            })}
        </Suspense>
    }.into_any()
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
fn watch_graph_papers(
    topic: TopicId,
    snapshot: Vec<domain::dto::PaperSummary>,
    refresh: impl Fn() + Copy + Send + Sync + 'static,
) {
    let snapshot = StoredValue::new(snapshot);
    let check = Action::new(move |_: &()| async move {
        if let Ok(current) = list_papers(topic, PaperFilter::default()).await
            && snapshot.try_with_value(|previous| *previous != current) == Some(true)
        {
            refresh();
        }
    });
    let check_once = move || {
        if check.pending().try_get_untracked() == Some(false) {
            check.dispatch(());
        }
    };
    Effect::new(move |_| {
        let listener = window_event_listener(leptos::ev::focus, move |_| check_once());
        on_cleanup(move || listener.remove());
        if let Ok(timer) = set_interval_with_handle(check_once, std::time::Duration::from_secs(4)) {
            on_cleanup(move || timer.clear());
        }
    });
}

#[component]
fn Explorer(
    topic: TopicId,
    graph: GraphView,
    hidden: Vec<GraphEdge>,
    selected: RwSignal<Option<Selection>>,
    focus: RwSignal<Option<PaperId>>,
    pair: RwSignal<[Option<PaperId>; 2]>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let threshold = RwSignal::new(graph.similarity_threshold);
    let pin = Callback::new(move |(id, x, y)| edit.run(Edit::Pin(id, x, y)));
    let activate_paper = Callback::new(move |id| {
        let paper = Some(Selection::Paper(id));
        if selected.get_untracked() == paper {
            selected.set(None);
            if focus.get_untracked().is_some() {
                focus.set(None);
            }
        } else {
            selected.set(paper);
        }
    });
    let hidden=hidden.into_iter().filter_map(|edge|{
        let a=graph.nodes.iter().find(|n|n.paper_id==edge.from)?;
        let b=graph.nodes.iter().find(|n|n.paper_id==edge.to)?;
        let label=format!("Restore {} · {} · {}",a.title,edge.label.as_str(),b.title);
        Some(view!{<button on:click=move|_|edit.run(Edit::Override(edge.id,Override::Restore))>{label}</button>})
    }).collect_view();
    let graph = StoredValue::new(graph);
    let visible = Memo::new(move |_| {
        let mut view = graph.get_value();
        if let Some(center) = focus.get()
            && view.nodes.iter().any(|node| node.paper_id == center)
        {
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
            <span class="graph-key shared"><svg aria-hidden="true" viewBox="0 0 24 12"><path stroke-dasharray="2 4" d="M0 6h24"/></svg>"Shared references"</span>
            <span class="graph-key manual"><svg aria-hidden="true" viewBox="0 0 24 12"><path d="M0 6h24"/></svg>"Manual"</span>
            <span class="graph-key cited-by" title="Circle size and number show how many papers in this view cite each paper">
                <svg aria-hidden="true" viewBox="0 0 24 12"><circle cx="5" cy="6" r="3"/><circle cx="17" cy="6" r="5.5"/></svg>
                "Cited by"
            </span>
            <button type="button" hidden=move||selected.get().is_none()&&focus.get().is_none()
                on:click=move|_|{selected.set(None);focus.set(None)}>"Clear selection"</button>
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
                        <GraphSvg topic graph selected activate_paper pin/>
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
                        Some(Selection::Edge(expected)) if let Some(edge)=graph.edges.into_iter().find(|e|e.identity(topic)==expected)=>view!{
                            <EdgePanel expected edge selected pair edit/>
                        }.into_any(),
                        _=>view!{<p>"Select a paper or a connection to see details."</p>}.into_any(),
                    }
                }}
                <h3>"Most connected"</h3>
                <ol>{move||{
                    let mut nodes=visible.get().nodes;
                    nodes.sort_by_key(|n|std::cmp::Reverse(n.degree));
                    nodes.into_iter().take(5).map(|n|view!{
                        <li><button on:click=move|_|activate_paper.run(n.paper_id)>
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
    let groups = [
        ("Cites", ConnectionKind::Cites, Some(true)),
        ("Cited by", ConnectionKind::Cites, Some(false)),
        ("Shared references", ConnectionKind::SharedReferences, None),
        ("Text similarity", ConnectionKind::Similar, None),
        ("Researcher annotations", ConnectionKind::Manual, None),
    ];
    let relationships = groups.into_iter().filter_map(|(name, kind, outgoing)| {
        let links: Vec<_> = graph.edges.iter().filter_map(|edge| {
            if edge.kind != kind || (edge.from != id && edge.to != id)
                || outgoing.is_some_and(|out| out != (edge.from == id)) {
                return None;
            }
            let other_id = if edge.from == id { edge.to } else { edge.from };
            let other = graph.nodes.iter().find(|node| node.paper_id == other_id)?;
            let label = if let Some(count) = edge.shared_work_count {
                format!("{} ({count})", other.title)
            } else if kind == ConnectionKind::Manual {
                format!("{} · {}", other.title, edge.label.as_str())
            } else {
                other.title.clone()
            };
            let expected = edge.identity(topic);
            Some(view!{<li><button type="button" on:click=move|_|selected.set(Some(Selection::Edge(expected)))>{label}</button></li>})
        }).collect();
        (!links.is_empty()).then(||view!{<div><h4>{name}</h4><ul>{links}</ul></div>})
    }).collect::<Vec<_>>();
    let isolated = relationships.is_empty();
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
        {relationships}
        {isolated.then(||view!{<p>"No visible connections for this paper."</p>})}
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
    expected: GraphEdgeIdentity,
    edge: GraphEdge,
    selected: RwSignal<Option<Selection>>,
    pair: RwSignal<[Option<PaperId>; 2]>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let id = edge.id;
    let detail = Resource::new(
        move || expected,
        |expected| get_connection(expected.connection_id, Some(expected)),
    );
    let manual = edge.kind == ConnectionKind::Manual;
    let title = format!("{} · {}", edge.label.as_str(), edge.origin.as_str());
    let heading = NodeRef::<html::H3>::new();
    Effect::new(move |_| {
        if let Some(heading) = heading.get() {
            let _ = heading.focus();
        }
    });
    let edge = StoredValue::new(edge);
    view! {
        <h3 node_ref=heading tabindex="-1">{title}</h3>
        <button type="button" on:click=move|_|pair.set([Some(expected.from),Some(expected.to)])>"Select both papers"</button>
        <Suspense fallback=||view!{<p>"Loading evidence…"</p>}>
            {move||Suspend::new(async move{
                match detail.await{
                    Ok(data)=>view!{<Evidence data expected edge=edge.get_value() selected edit/>}.into_any(),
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
fn ComparePanel(
    topic: TopicId,
    pair: RwSignal<[Option<PaperId>; 2]>,
    candidates: Vec<PaperRef>,
) -> impl IntoView {
    let candidates = StoredValue::new(candidates);
    let choice = Memo::new(move |_| {
        let [Some(first), Some(second)] = pair.get() else {
            return None;
        };
        (first != second
            && candidates.with_value(|papers| {
                [first, second]
                    .into_iter()
                    .all(|id| papers.iter().any(|paper| paper.paper_id == id))
            }))
        .then_some([first, second])
    });
    let revision = RwSignal::new(0_u32);
    Effect::new(move |_| {
        pair.track();
        revision.update(|revision| *revision = revision.wrapping_add(1));
    });
    let compare = Action::new(move |request: &(u32, [PaperId; 2])| {
        let (revision, ids) = *request;
        async move {
            let aspects = [
                "Method",
                "Dataset or study population",
                "Evaluation measure",
                "Findings",
                "Evaluation conditions",
            ]
            .map(str::to_owned)
            .to_vec();
            (
                revision,
                ids,
                compare_papers(topic, ids.to_vec(), aspects).await,
            )
        }
    });
    let picker = |slot: usize, label| {
        let options = candidates.get_value().into_iter().map(|paper| {
            let id = paper.paper_id;
            view! { <option value=id.to_string() prop:selected=move||pair.get().get(slot)==Some(&Some(id))>{paper.title}</option> }
        }).collect_view();
        view! {
            <label>{label}<select on:change=move|event|{
                let id=event_target_value(&event).parse().ok();
                pair.update(|pair|if let Some(item)=pair.get_mut(slot){*item=id});
            }>
                <option value="" prop:selected=move||pair.get().get(slot)==Some(&None)>"Choose a ready paper"</option>
                {move||pair.get().get(slot).copied().flatten().filter(|id|!candidates.with_value(|papers|papers.iter().any(|p|p.paper_id==*id))).map(|id|view!{
                    <option value=id.to_string() prop:selected=true disabled>{format!("Paper {id} · unavailable")}</option>
                })}
                {options}
            </select></label>
        }
    };
    view! {
        <section class="graph-compare" aria-label="Compare topic papers">
            <h3>"Compare papers"</h3>
            <div class="graph-tools">
                {picker(0,"First paper")}{picker(1,"Second paper")}
                <button type="button" disabled=move||choice.get().is_none()||compare.pending().get()
                    on:click=move|_|if let Some(ids)=choice.get_untracked(){compare.dispatch((revision.get_untracked(),ids));}>
                    "Compare evidence"
                </button>
                {move||choice.get().map(|[first,second]|view!{
                    <a href=format!("/topics/{topic}/ask?paper={first}&paper={second}")>"Ask Chat about these papers"</a>
                })}
            </div>
            {move||match pair.get(){
                [Some(first),Some(second)] if first==second => Some(view!{<p role="status">"Choose two different papers."</p>}),
                [Some(_),Some(_)] if choice.get().is_none() => Some(view!{<p role="status">"Choose a paper with ready text to replace the unavailable source."</p>}),
                _ => None,
            }}
            {move||compare.pending().get().then(||view!{<p role="status">"Comparing papers…"</p>})}
            {move||compare.value().get().filter(|(version,ids,_)|*version==revision.get()&&choice.get()==Some(*ids)).map(|(_,_,result)|match result {
                Ok(table)=>view!{<GraphComparisonView table/>}.into_any(),
                Err(error)=>view!{<p role="alert">{error.to_string()}</p>}.into_any(),
            })}
        </section>
    }
}

#[component]
fn Evidence(
    data: ConnectionDetail,
    expected: GraphEdgeIdentity,
    edge: GraphEdge,
    selected: RwSignal<Option<Selection>>,
    edit: Callback<Edit>,
) -> impl IntoView {
    let from = edge.from;
    let ids = data.papers.each_ref().map(|p| p.paper_id);
    let titles = data.papers.each_ref().map(|p| p.title.clone());
    let links=data.papers.into_iter().map(|p|view!{
        <li><button on:click=move|_|selected.set(Some(Selection::Paper(p.paper_id)))>{p.title}</button></li>
    }).collect_view();
    view! {
        <ol>{links}</ol>
        {match data.evidence{
            ConnectionEvidence::Manual{note}=>view!{<p>"Researcher annotation"</p><ManualForm from targets=vec![] edit existing=edge note=note.unwrap_or_default()/>}.into_any(),
            ConnectionEvidence::SharedReferences{work_count}=>view!{<SharedReferences expected titles work_count/>}.into_any(),
            ConnectionEvidence::Similar{description,cited_passage_ids,score}=>view!{
                <p>{format!("{:.1}% similarity",score*100.)}</p>
                <p>{description.unwrap_or_else(||"A cited description is unavailable. Reopen the link to retry.".to_owned())}</p>
                {ids.into_iter().zip(cited_passage_ids).enumerate().map(|(i,(paper,passage))|view!{
                    <a href=format!("/papers/{paper}?passage={passage}")>{format!("Open S{} ",i+1)}</a>
                }).collect_view()}
            }.into_any(),
            ConnectionEvidence::Cites{citing_sentence,citing_passage_id,..}=>{
                view!{
                    <p>{format!("{} cites {}",titles[0],titles[1])}</p>
                    {data.reference.map(|entry|view!{<p>{entry.raw_text}" · "{reference_origin(entry.source)}</p>})}
                    {citing_sentence.zip(citing_passage_id).map_or_else(
                        ||view!{<p>"Citing passage unavailable."</p>}.into_any(),
                        |(text,id)|view!{<blockquote>{text}</blockquote><a href=format!("/papers/{from}?passage={id}")>"Open citing passage"</a>}.into_any(),
                    )}
                }.into_any()
            }
        }}
    }
}

fn reference_origin(source: domain::enums::ReferenceSource) -> &'static str {
    match source {
        domain::enums::ReferenceSource::Parsed => "Parsed bibliography",
        domain::enums::ReferenceSource::Openalex => "OpenAlex metadata",
    }
}

#[component]
fn SharedReferences(
    expected: GraphEdgeIdentity,
    titles: [String; 2],
    work_count: u32,
) -> impl IntoView {
    let offset = RwSignal::new(0_u32);
    let titles = StoredValue::new(titles);
    let page = Resource::new(
        move || offset.get(),
        move |offset| get_shared_references(expected, offset, None),
    );
    view! {
        <p>{format!("{work_count} shared {}",if work_count==1{"work"}else{"works"})}</p>
        <Suspense fallback=||view!{<p>"Loading bibliography…"</p>}>
            {move||Suspend::new(async move{
                match page.await{
                    Ok(data)=>view!{
                        {data.matches.into_iter().map(|record|{
                            let rows=titles.get_value().into_iter().zip(record.entries).map(|(title,entry)|view!{
                                <dt>{title}</dt><dd>{entry.raw_text}" · "{reference_origin(entry.source)}</dd>
                            }).collect_view();
                            view!{<h4>{record.work_key}</h4><dl class="graph-evidence-list">{rows}</dl>}
                        }).collect_view()}
                        <div class="graph-tools">
                            <button type="button" disabled=move||offset.get()==0 on:click=move|_|offset.update(|offset|*offset=offset.saturating_sub(20))>"Previous references"</button>
                            {data.next_offset.map(|next|view!{<button type="button" on:click=move|_|offset.set(next)>"Next references"</button>})}
                        </div>
                    }.into_any(),
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                }
            })}
        </Suspense>
    }
}
