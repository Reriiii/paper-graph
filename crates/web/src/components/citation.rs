//! Validated citations open an isolated paper reader at the saved passage.
use super::markdown::Markdown;
use domain::dto::CitationView;
use leptos::prelude::*;

#[component]
pub fn CitedText(text: String, citations: Vec<CitationView>) -> impl IntoView {
    let selected = RwSignal::new(None::<CitationView>);
    let allowed_markers = citations
        .iter()
        .map(|c| c.marker.clone())
        .collect::<std::collections::BTreeSet<_>>();
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    let markers = citations.clone();
    view! {
    <div class="answer-text" on:click=move |_event|{
    #[cfg(all(target_arch="wasm32",feature="hydrate"))]
    {
    use wasm_bindgen::JsCast;
    if let Some(marker)=_event.target().and_then(|el|el.dyn_into::<web_sys::Element>().ok()).and_then(|el|el.get_attribute("data-marker")){
    selected.set(markers.iter().find(|c| c.marker==marker).cloned());
    }
    }
    }><Markdown text allowed_markers/></div>
    <CitationList citations selected/>
    }
}

#[component]
pub fn Citations(citations: Vec<CitationView>) -> impl IntoView {
    view! {<CitationList citations selected=RwSignal::new(None)/>}
}

#[component]
fn CitationList(
    citations: Vec<CitationView>,
    selected: RwSignal<Option<CitationView>>,
) -> impl IntoView {
    let mut seen = std::collections::BTreeSet::new();
    let links=citations.into_iter().filter(|c|seen.insert(c.marker.clone())).map(|c|{
let label=format!("{} · {} · p. {}{}",c.marker,c.paper_title,c.page,if c.passage_id.is_none(){" · source removed"}else{""});
view!{<button type="button" class="citation-link" title=c.quote.clone() on:click=move |_|selected.set(Some(c.clone()))>{label}</button>}
}).collect_view();
    view! {
    <div class="citation-list">{links}</div>
    {move ||selected.get().map(|c|{
    let link=c.paper_id.zip(c.passage_id).map(|(paper,passage)|format!("/papers/{paper}?passage={passage}"));
    view!{
    <aside class="citation-panel" aria-label="Cited passage">
    <button type="button" on:click=move |_|selected.set(None)>"Close reader"</button>
    <h3>{c.paper_title}" · p. "{c.page}</h3>
    <blockquote>{c.quote}</blockquote>
    {match link{
    Some(url)=>view!{<a href=url.clone() target="_blank" rel="noopener noreferrer">"Open paper in a new tab"</a>
    <iframe src=url title="Cited paper"></iframe>}.into_any(),
    None=>view!{<p>"Source removed. This excerpt was saved with the answer."</p>}.into_any()
    }}
    </aside>
    }
    })}
    }
}
