//! SVG viewport with pointer panning, zoom, and drag-to-pin.
use domain::{
    dto::{GraphNode, GraphView},
    enums::ConnectionKind,
    ids::{ConnectionId, PaperId},
};
use leptos::{ev, html, prelude::*};
use std::collections::HashMap;

use super::icon::{Glyph, Icon};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Paper(PaperId),
    Edge(ConnectionId),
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

fn radius(n: &GraphNode) -> f64 {
    9. + (f64::from(n.degree).sqrt() * 3.2).min(16.)
}

fn path(from: &GraphNode, to: &GraphNode, bend: f64) -> String {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = dx.hypot(dy).max(1.);
    let cx = (from.x + to.x) * 0.5 - dy * bend / len;
    let cy = (from.y + to.y) * 0.5 + dx * bend / len;
    let scale = (radius(to) + 3.) / (cx - to.x).hypot(cy - to.y).max(1.);
    let x = to.x + (cx - to.x) * scale;
    let y = to.y + (cy - to.y) * scale;
    format!("M {} {} Q {cx} {cy} {x} {y}", from.x, from.y)
}

/// Present distinct edge styles plus keyboard-selectable nodes and links.
#[component]
pub(crate) fn GraphSvg(
    graph: GraphView,
    selected: RwSignal<Option<Selection>>,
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
    let nodes: HashMap<_, _> = graph.nodes.iter().map(|n| (n.paper_id, n)).collect();
    let edges=graph.edges.into_iter().filter_map(|edge|{
        let a=nodes.get(&edge.from)?;
        let b=nodes.get(&edge.to)?;
        let bend=match edge.kind{
            ConnectionKind::Cites=>18.,
            ConnectionKind::Similar=>0.,
            ConnectionKind::Manual=>-34.,
        };
        let d=path(a,b,bend);
        let label=format!("{} · {} · {}",a.title,edge.label.as_str(),b.title);
        let selection=Some(Selection::Edge(edge.id));
        Some(view!{
            <g class="graph-edge" class:active=move||selected.get()==selection data-kind=edge.kind.as_str()
                role="button" tabindex="0" aria-label=label.clone()
                on:pointerdown=move|e|e.stop_propagation()
                on:click=move|_|selected.set(selection)
                on:keydown=move|e|if e.key()=="Enter"{selected.set(selection)}>
                <title>{label.clone()}</title>
                <path d=d.clone() class="edge-hit"/>
                <path d=d class="edge-stroke" marker-end=edge.directed.then_some("url(#graph-arrow)")/>
            </g>
        })
    }).collect_view();
    let large = graph.nodes.len() > 40;
    let marks=graph.nodes.into_iter().map(|n|{
        let id=n.paper_id;
        let selection=Some(Selection::Paper(id));
        let (x,y)=(n.x,n.y);
        let r=radius(&n);
        let title=format!("{} · {} connections",n.title,n.degree);
        let short=move || {
            let mut label:String=n.title.chars().take(label_limits.get().0).collect();
            if label.len()<n.title.len(){label.push('…')}
            label
        };
        view!{
            <g class="graph-node" class:pinned=n.pinned class:active=move||selected.get()==selection class:compact=large
                role="button" tabindex="0" aria-label=title.clone()
                transform=move||{
                    let (_,x,y)=preview.get().filter(|p|p.0==id).unwrap_or((id,x,y));
                    format!("translate({x} {y})")
                }
                on:pointerdown=move|event|{start(&event,Some(id),(x,y));selected.set(selection)}
                on:click=move|_|selected.set(selection)
                on:keydown=move|e|if e.key()=="Enter"{selected.set(selection)}>
                <title>{title.clone()}</title>
                <circle r=r/>
                <text y="4" text-anchor="middle" class="node-degree">{n.degree}</text>
                <text class="node-label" text-anchor="middle"
                    transform=move || {
                        let scale = label_scale.get();
                        let cam = camera.get();
                        let half_width = viewport.get().0 * 0.5;
                        let padding = label_limits.get().1;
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
                if let Some(d)=drag.get_untracked() && let Some(id)=d.paper{
                    let (x,y)=d.position(&e);
                    if (x-d.origin.0).hypot(y-d.origin.1)>3.*d.scale{pin.run((id,x,y))}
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
                {edges}
                {marks}
            </svg>
        </div>
    }.into_any()
}
