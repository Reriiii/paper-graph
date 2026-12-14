//! Validated citations open the saved passage beside the cited answer context.
use std::collections::BTreeMap;

use super::markdown::Markdown;
use domain::dto::CitationView;
use leptos::{ev::MouseEvent, html, prelude::*};

#[component]
pub fn CitedText(text: String, citations: Vec<CitationView>) -> impl IntoView {
    let reader = Reader::new();
    let answer = NodeRef::<html::Div>::new();
    let mut marker_labels = BTreeMap::new();
    for citation in &citations {
        marker_labels
            .entry(citation.marker.clone())
            .or_insert_with(|| citation_label(citation));
    }
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    let inline_citations = citations.clone();

    view! {
        <div class="answer-text" node_ref=answer on:click=move |_event| {
            #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
            if let Some(button) = browser::trigger(&_event)
                && let Some(marker) = button.get_attribute("data-marker")
                && let Some(citation) = inline_citations.iter().find(|item| item.marker == marker)
            {
                reader.open(citation, browser::claim(&button), Some(button));
            }
        }>
            <Markdown text marker_labels/>
        </div>
        <CitationList citations reader answer/>
        <CitationReader reader/>
    }
}

#[component]
pub fn Citations(citations: Vec<CitationView>, #[prop(optional)] claim: String) -> impl IntoView {
    let reader = Reader::new();
    view! {
        <CitationList citations reader claim=claim/>
        <CitationReader reader/>
    }
}

#[derive(Clone, Copy)]
struct Reader {
    dialog: NodeRef<html::Dialog>,
    selected: RwSignal<Option<(CitationView, Option<String>)>>,
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    trigger: StoredValue<Option<web_sys::HtmlElement>, LocalStorage>,
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    frame_keys: StoredValue<Option<browser::FrameKeys>>,
}

impl Reader {
    fn new() -> Self {
        Self {
            dialog: NodeRef::new(),
            selected: RwSignal::new(None),
            #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
            trigger: StoredValue::new_local(None),
            #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
            frame_keys: StoredValue::new(None),
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    fn open(
        self,
        citation: &CitationView,
        claim: Option<String>,
        trigger: Option<web_sys::HtmlElement>,
    ) {
        if let Some(dialog) = self.dialog.get_untracked() {
            self.selected.set(Some((citation.clone(), claim)));
            if dialog.show_modal().is_ok() {
                self.trigger.set_value(trigger);
            }
        }
    }

    fn close(self) {
        if let Some(dialog) = self.dialog.get_untracked() {
            dialog.close();
        }
    }

    fn after_close(self) {
        self.selected.set(None);
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        {
            self.frame_keys.set_value(None);
            self.trigger.update_value(|trigger| {
                if let Some(button) = trigger.take().filter(|button| button.is_connected()) {
                    let _ = button.focus();
                }
            });
        }
    }
}

#[component]
fn CitationList(
    citations: Vec<CitationView>,
    reader: Reader,
    #[prop(optional)] answer: NodeRef<html::Div>,
    #[prop(optional)] claim: String,
) -> impl IntoView {
    let mut seen = std::collections::BTreeSet::new();
    let links = citations
        .into_iter()
        .filter(|citation| seen.insert(citation.marker.clone()))
        .map(|citation| {
            let label = citation_label(&citation);
            let quote = citation.quote.clone();
            let claim = claim.clone();
            let open = move |event: MouseEvent| {
                #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
                {
                    let context = answer.get_untracked()
                        .and_then(|answer| browser::first_claim(&answer, &citation.marker))
                        .or_else(|| (!claim.is_empty()).then(|| claim.clone()));
                    reader.open(&citation, context, browser::trigger(&event));
                }
                #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
                let _ = (&event, &citation, answer, &claim, reader);
            };
            view! {
                <button type="button" class="citation-link" title=quote on:click=open>{label}</button>
            }
        })
        .collect_view();
    view! { <div class="citation-list">{links}</div> }
}

fn citation_label(citation: &CitationView) -> String {
    let removed = if citation.passage_id.is_none() {
        " · source removed"
    } else {
        ""
    };
    format!(
        "{} · {} · p. {}{removed}",
        citation.marker, citation.paper_title, citation.page
    )
}

#[component]
fn CitationReader(reader: Reader) -> impl IntoView {
    view! {
        <dialog class="citation-panel" aria-label="Cited passage" node_ref=reader.dialog
            on:close=move |_| reader.after_close()>
            <div class="citation-panel-header">
                <h3>"Cited passage"</h3>
                <button type="button" autofocus on:click=move |_| reader.close()>"Close reader"</button>
            </div>
            {move || reader.selected.get().map(|(citation, claim)| {
                let has_claim = claim.is_some();
                let link = citation.paper_id.zip(citation.passage_id)
                    .map(|(paper, passage)| format!("/papers/{paper}?passage={passage}"));
                view! {
                    <div class="citation-context" class:with-claim=has_claim>
                        {claim.map(|claim| view! {
                            <section class="citation-claim">
                                <h4>"Cited claim · "{citation.marker.clone()}</h4>
                                <p>{claim}</p>
                            </section>
                        })}
                        <section class="citation-evidence">
                            <h4>{citation.paper_title}</h4>
                            <p class="citation-page">{format!("p. {}", citation.page)}</p>
                            <blockquote>{citation.quote}</blockquote>
                            {match link {
                                Some(url) => view! {
                                    <a href=url.clone() target="_blank" rel="noopener noreferrer">
                                        "Open paper in a new tab"
                                    </a>
                                    <iframe src=format!("{url}&view=passage") title="Extracted paper text" on:load=move |_event| {
                                        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
                                        reader.frame_keys.set_value(browser::frame_keys(reader, &_event));
                                    }/>
                                }.into_any(),
                                None => view! {
                                    <p>"Source removed. This excerpt was saved with the answer."</p>
                                }.into_any(),
                            }}
                        </section>
                    </div>
                }
            })}
        </dialog>
    }
}

#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
mod browser {
    use super::*;
    use leptos::tachys::renderer::{RemoveEventHandler, dom::Dom};
    use wasm_bindgen::JsCast;
    use web_sys::{Element, Event, HtmlElement, HtmlIFrameElement, KeyboardEvent};

    pub(super) type FrameKeys = RemoveEventHandler<Element>;

    pub(super) fn frame_keys(reader: Reader, event: &Event) -> Option<FrameKeys> {
        let frame = event.target()?.dyn_into::<HtmlIFrameElement>().ok()?;
        // A key pressed inside the embedded paper stays in its own document.
        let root = frame.content_document()?.document_element()?;
        Some(Dom::add_event_listener(
            &root,
            "keydown",
            Box::new(move |event| {
                // A native keydown is a KeyboardEvent. A checked cast would
                // compare constructors across the iframe and parent windows.
                let key = event.unchecked_into::<KeyboardEvent>();
                if key.is_trusted() && !key.default_prevented() && key.key() == "Escape" {
                    key.prevent_default();
                    reader.close();
                }
            }),
        ))
    }

    pub(super) fn trigger(event: &MouseEvent) -> Option<HtmlElement> {
        event.target()?.dyn_into().ok()
    }

    pub(super) fn claim(button: &HtmlElement) -> Option<String> {
        let block = button
            .closest("p, li, td, th, h1, h2, h3, h4, h5, h6")
            .ok()??;
        let text = block.dyn_into::<HtmlElement>().ok()?.inner_text();
        (!text.trim().is_empty()).then_some(text)
    }

    pub(super) fn first_claim(answer: &Element, marker: &str) -> Option<String> {
        let button = answer
            .query_selector(&format!("button[data-marker='{marker}']"))
            .ok()??;
        claim(&button.dyn_into().ok()?)
    }
}
