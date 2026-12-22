//! SVG viewport with pointer panning, zoom, and drag-to-pin.
use domain::{
    dto::{GraphEdge, GraphEdgeIdentity, GraphNode, GraphView},
    enums::{ConnectionKind, PaperStatus},
    ids::{PaperId, TopicId},
};
use leptos::{ev, html, prelude::*};
use std::collections::{BTreeMap, HashMap, HashSet};

use super::icon::{Glyph, Icon};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Paper(PaperId),
    Edge(GraphEdgeIdentity),
}

#[derive(Clone, PartialEq)]
struct EdgePath {
    edge: GraphEdge,
    path: String,
    label: String,
}
#[derive(Clone, Copy)]
struct Camera {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    zoom: f64,
}

impl Camera {
    fn fit(nodes: &[GraphNode]) -> Self {
        let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for n in nodes {
            left = left.min(n.x);
            right = right.max(n.x);
            top = top.min(n.y);
            bottom = bottom.max(n.y);
        }
        Self {
            x: (left + right) * 0.5,
            y: (top + bottom) * 0.5,
            width: (right - left + 210.).max(440.),
            height: (bottom - top + 130.).max(300.),
            zoom: 1.,
        }
    }
    fn view_box(self) -> String {
        let w = self.width / self.zoom;
        let h = self.height / self.zoom;
        format!("{} {} {w} {h}", self.x - w / 2., self.y - h / 2.)
    }
    fn zoom(&mut self, ratio: f64) {
        self.zoom = (self.zoom * ratio).clamp(0.25, 12.)
    }
}
#[derive(Clone, Copy)]
struct Drag {
    paper: Option<PaperId>,
    start: (f64, f64),
    origin: (f64, f64),
    scale: f64,
}
impl Drag {
    fn position(self, e: &ev::PointerEvent) -> (f64, f64) {
        let dx = f64::from(e.client_x()) - self.start.0;
        let dy = f64::from(e.client_y()) - self.start.1;
        let sign = if self.paper.is_none() { -1. } else { 1. };
        (
            self.origin.0 + dx * sign * self.scale,
            self.origin.1 + dy * sign * self.scale,
        )
    }
}

fn citing_papers(edges: &[GraphEdge]) -> HashMap<PaperId, HashSet<PaperId>> {
    let mut incoming = HashMap::new();
    for edge in edges {
        if edge.kind == ConnectionKind::Cites && edge.from != edge.to {
            incoming
                .entry(edge.to)
                .or_insert_with(HashSet::new)
                .insert(edge.from);
        }
    }
    incoming
}

fn radius(cited_by: usize) -> f64 {
    // Keep uncited nodes selectable and taper growth for highly cited papers.
    let count = cited_by as f64;
    12. + 24. * (count / (count + 6.)).sqrt()
}

fn label_length(gaps: &[(f64, f64)], scale: f64, limit: usize) -> usize {
    // Reserve half the gap on either side for labels on the same screen row.
    gaps.iter()
        .filter(|(_, dy)| *dy < 18. * scale)
        .map(|(dx, _)| ((dx / scale / 11.) as usize).saturating_sub(1).max(2))
        .fold(limit, usize::min)
}

fn path(from: &GraphNode, to: &GraphNode, bend: f64, target_radius: f64) -> String {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = dx.hypot(dy).max(1.);
    let cx = (from.x + to.x) * 0.5 - dy * bend / len;
    let cy = (from.y + to.y) * 0.5 + dx * bend / len;
    let scale = (target_radius + 3.) / (cx - to.x).hypot(cy - to.y).max(1.);
    let x = to.x + (cx - to.x) * scale;
    let y = to.y + (cy - to.y) * scale;
    format!("M {} {} Q {cx} {cy} {x} {y}", from.x, from.y)
}

/// Present distinct edge styles plus keyboard-selectable nodes and links.
#[component]
pub(crate) fn GraphSvg(
    topic: TopicId,
    graph: GraphView,
    selected: RwSignal<Option<Selection>>,
    activate_paper: Callback<PaperId>,
    pin: Callback<(PaperId, f64, f64)>,
) -> impl IntoView {
    let fit = Camera::fit(&graph.nodes);
    let camera = RwSignal::new(fit);
    let drag = RwSignal::new(None::<Drag>);
    let preview = RwSignal::new(None::<(PaperId, f64, f64)>);
    let frame = NodeRef::<html::Div>::new();
    // Convert CSS pixels to viewBox units so fitting a wide graph keeps titles legible.
    let viewport = RwSignal::new((fit.width, fit.height));
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        if let Some(element) = frame.get() {
            let measure = move || {
                viewport.set((
                    f64::from(element.client_width().max(1)),
                    f64::from(element.client_height().max(1)),
                ));
            };
            measure();
            let listener = window_event_listener(ev::resize, move |_| measure());
            on_cleanup(move || listener.remove());
        }
    });
    let label_scale = Memo::new(move |_| {
        let (width, height) = viewport.get();
        (fit.width / width).max(fit.height / height) / camera.get().zoom
    });
    // Narrow labels need less edge padding so they stay close to their own node.
    let label_limits = Memo::new(move |_| {
        if viewport.get().0 < 440. {
            (10, 48.)
        } else {
            (22, 88.)
        }
    });
    let start = move |event: &ev::PointerEvent, paper, origin| {
        event.stop_propagation();
        if !event.is_primary() || event.button() != 0 {
            return;
        }
        let Some(el) = frame.get() else { return };
        let cam = camera.get_untracked();
        let scale = (cam.width / f64::from(el.client_width().max(1)))
            .max(cam.height / f64::from(el.client_height().max(1)))
            / cam.zoom;
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        let _ = el.set_pointer_capture(event.pointer_id());
        drag.set(Some(Drag {
            paper,
            start: (event.client_x().into(), event.client_y().into()),
            origin,
            scale,
        }));
    };
    let incoming = citing_papers(&graph.edges);
    let links = StoredValue::new(
        graph
            .edges
            .iter()
            .map(|edge| (edge.from, edge.to))
            .collect::<Vec<_>>(),
    );
    let highlighted = Memo::new(move |_| match selected.get() {
        Some(Selection::Paper(id)) => Some(links.with_value(|links| {
            let mut near = HashSet::from([id]);
            for &(from, to) in links {
                if from == id || to == id {
                    near.extend([from, to]);
                }
            }
            near
        })),
        Some(Selection::Edge(edge)) => Some(HashSet::from([edge.from, edge.to])),
        None => None,
    });
    let cited_by = |id: PaperId| incoming.get(&id).map_or(0, HashSet::len);
    let nodes: HashMap<_, _> = graph.nodes.iter().map(|n| (n.paper_id, n)).collect();
    let dense = graph.edges.len() > 100;
    let edge_tab_index = if dense { "-1" } else { "0" };
    let mut background = BTreeMap::<_, String>::new();
    let routes: Vec<_> = graph
        .edges
        .into_iter()
        .filter_map(|edge| {
            let a = nodes.get(&edge.from)?;
            let b = nodes.get(&edge.to)?;
            let bend = match edge.kind {
                ConnectionKind::Cites => 18.,
                ConnectionKind::Similar => 0.,
                ConnectionKind::Manual => -34.,
                ConnectionKind::SharedReferences => 36.,
            };
            let d = path(a, b, bend, radius(cited_by(b.paper_id)));
            // Draw the whole dense overview with one path per undirected relationship kind.
            if dense && !edge.directed {
                let paths = background.entry(edge.kind.as_str()).or_default();
                paths.push_str(&d);
                paths.push(' ');
            }
            let label = format!("{} · {} · {}", a.title, edge.label.as_str(), b.title);
            Some(EdgePath {
                edge,
                path: d,
                label,
            })
        })
        .collect();
    let routes = StoredValue::new(routes);
    let interactive = Memo::new(move |_| {
        let focus = dense.then(|| selected.get()).flatten();
        routes.with_value(|routes| {
            routes
                .iter()
                .filter(|arc| {
                    !dense
                        || arc.edge.directed
                        || match focus {
                            Some(Selection::Paper(id)) => arc.edge.from == id || arc.edge.to == id,
                            Some(Selection::Edge(expected)) => {
                                arc.edge.id == expected.connection_id
                            }
                            None => false,
                        }
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let background = background
        .into_iter()
        .map(|(kind, d)| {
            view! {
                <g class="graph-overview-edge" aria-hidden="true" data-kind=kind>
                    <path d=d class="edge-stroke"/>
                </g>
            }
        })
        .collect_view();
    let edge_control = move |arc: EdgePath| {
        let EdgePath {
            edge,
            path: d,
            label,
        } = arc;
        let identity = edge.identity(topic);
        let selection = Some(Selection::Edge(identity));
        view! {
            <g class="graph-edge" class:active=move||selected.get()==selection data-kind=edge.kind.as_str()
                class:dimmed=move||match selected.get(){
                    Some(Selection::Paper(id))=>identity.from!=id&&identity.to!=id,
                    Some(Selection::Edge(id))=>id!=identity,
                    None=>false,
                }
                role="button" tabindex=edge_tab_index aria-label=label.clone()
                on:pointerdown=move|e|e.stop_propagation()
                on:click=move|_|selected.set(selection)
                on:keydown=move|e|if matches!(e.key().as_str(),"Enter"|" "){
                    e.prevent_default();selected.set(selection)
                }>
                <title>{label.clone()}</title>
                <path d=d.clone() class="edge-hit"/>
                <path d=d class="edge-stroke" marker-end=edge.directed.then_some("url(#graph-arrow)")/>
            </g>
        }
    };
    let large = graph.nodes.len() > 40;
    // Larger graphs already show just the active label.
    let positions: Vec<_> = graph
        .nodes
        .iter()
        .take_while(|_| !large)
        .map(|n| (n.paper_id, n.x, n.y))
        .collect();
    let marks=graph.nodes.into_iter().map(|n|{
        let id=n.paper_id;
        let selection=Some(Selection::Paper(id));
        let (x,y)=(n.x,n.y);
        let gaps: Vec<_> = positions.iter().filter(|(other, ..)| *other != id)
            .map(|(_, a, b)| ((x-a).abs(), (y-b).abs())).collect();
        let count=cited_by(id);
        let r=radius(count);
        let name = if n.status == PaperStatus::Failed { format!("Failed · {}", n.title) } else { n.title };
        let title=format!("{name} · Cited by {count} · {} connections",n.degree);
        let limit = Memo::new(move |_| label_length(&gaps, label_scale.get(), label_limits.get().0));
        let short=move || {
            let mut label:String=name.chars().take(limit.get()).collect();
            if label.len()<name.len(){label.push('…')}
            label
        };
        view!{
            <g class="graph-node" class:pinned=n.pinned class:active=move||selected.get()==selection class:compact=large
                class:dimmed=move||highlighted.with(|near|near.as_ref().is_some_and(|near|!near.contains(&id)))
                role="button" tabindex="0" aria-label=title.clone()
                transform=move||{
                    let (_,x,y)=preview.get().filter(|p|p.0==id).unwrap_or((id,x,y));
                    format!("translate({x} {y})")
                }
                on:pointerdown=move|event|start(&event,Some(id),(x,y))
                on:click=move|e|if e.detail()==0 {activate_paper.run(id)}
                on:keydown=move|e|if matches!(e.key().as_str(),"Enter"|" "){
                    e.prevent_default();
                    if !e.repeat(){activate_paper.run(id)}
                }>
                <title>{title.clone()}</title>
                <circle r=r/>
                <text y="4" text-anchor="middle" class="node-citations">{count}</text>
                <text class="node-label" text-anchor="middle"
                    transform=move || {
                        let scale = label_scale.get();
                        let cam = camera.get();
                        let half_width = viewport.get().0 * 0.5;
                        let padding = f64::min(label_limits.get().1, (limit.get() + 1) as f64 * 4.5);
                        let margin = (half_width - padding).max(0.);
                        let offset = (x - cam.x) / scale;
                        let shift = (offset.clamp(-margin, margin) - offset).clamp(-padding, padding) * scale;
                        let y = r + 16. * scale;
                        format!("translate({shift} {y}) scale({scale})")
                    }>{short}</text>
            </g>
        }
    }).collect_view();
    view! {
        <div class="graph-tools">
            <button type="button" class="icon-button" aria-label="Zoom in" title="Zoom in"
                on:click=move|_|camera.update(|c|c.zoom(1.25))><Icon glyph=Glyph::Add/></button>
            <button type="button" class="icon-button" aria-label="Zoom out" title="Zoom out"
                on:click=move|_|camera.update(|c|c.zoom(0.8))><Icon glyph=Glyph::Minus/></button>
            <button type="button" class="icon-button" aria-label="Fit graph" title="Fit graph"
                on:click=move|_|camera.set(fit)><Icon glyph=Glyph::Fit/></button>
            <span>"Drag a paper to pin. Drag the background to pan."</span>
        </div>
        <div class="graph-viewport" node_ref=frame
            on:pointermove=move|e|{
                if let Some(d)=drag.get_untracked(){
                    let (x,y)=d.position(&e);
                    if let Some(id)=d.paper {preview.set(Some((id,x,y)))}
                    else{camera.update(|c|{c.x=x;c.y=y})}
                }
            }
            on:pointercancel=move|_|{drag.set(None);preview.set(None)}
            on:pointerup=move|e|{
                if !e.is_primary() || e.button()!=0 {return}
                if let Some(d)=drag.get_untracked() && let Some(id)=d.paper{
                    let (x,y)=d.position(&e);
                    if (x-d.origin.0).hypot(y-d.origin.1)>3.*d.scale{
                        selected.set(Some(Selection::Paper(id)));
                        pin.run((id,x,y));
                    }else{
                        activate_paper.run(id);
                    }
                }
                preview.set(None);
                drag.set(None);
            }>
            <svg viewBox=move||camera.get().view_box() role="group" aria-label="Paper connections"
                on:pointerdown=move|event|{let c=camera.get_untracked();start(&event,None,(c.x,c.y))}
                on:wheel=move|e|{e.prevent_default();camera.update(|c|c.zoom(if e.delta_y()<0.{1.15}else{1./1.15}))}>
                <defs><marker id="graph-arrow" orient="auto" markerWidth="6" markerHeight="6" refX="6" refY="3">
                    <path d="M0 0 L6 3 L0 6 Z" fill="var(--cites)"/>
                </marker></defs>
                {background}
                <For each=move||interactive.get() key=|arc|arc.edge.id children=edge_control/>
                {marks}
            </svg>
        </div>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::{enums::ConnectionOrigin, ids::ConnectionId, values::ConnectionLabel};

    #[test]
    fn labels_shorten_for_neighbors_on_the_same_screen_row() {
        let gaps = [(110., 12.), (20., 60.)];
        assert_eq!(label_length(&gaps, 1., 22), 9);
        assert_eq!(label_length(&gaps, 0.5, 22), 22);
        assert_eq!(label_length(&gaps, 2., 10), 4);
        assert_eq!(label_length(&[], 1., 10), 10);
    }

    #[test]
    fn size_counts_distinct_citing_papers_only() -> Result<(), Box<dyn std::error::Error>> {
        let label = ConnectionLabel::new("citation")?;
        let edge = |from, to, kind| GraphEdge {
            id: ConnectionId::new(from),
            kind,
            from: PaperId::new(from),
            to: PaperId::new(to),
            directed: true,
            label: label.clone(),
            origin: ConnectionOrigin::Auto,
            shared_work_count: None,
        };
        let counts = citing_papers(&[
            edge(1, 2, ConnectionKind::Cites),
            edge(1, 2, ConnectionKind::Cites),
            edge(3, 2, ConnectionKind::Cites),
            edge(2, 3, ConnectionKind::Cites),
            edge(4, 2, ConnectionKind::Similar),
            edge(4, 1, ConnectionKind::Manual),
        ]);
        assert!(!counts.contains_key(&PaperId::new(1)));
        assert_eq!(counts.get(&PaperId::new(2)).map(HashSet::len), Some(2));
        assert_eq!(counts.get(&PaperId::new(3)).map(HashSet::len), Some(1));
        assert!(radius(0) > 0. && radius(0) < radius(1) && radius(1) < radius(2));
        assert!(radius(10) < radius(100) && radius(100) < 36.);
        Ok(())
    }
}
