//! Validated citations open the saved passage beside the cited answer context.
use std::collections::BTreeMap;

use super::{
    icon::{Glyph, Icon},
    markdown::Markdown,
};
use domain::{
    dto::{CitationView, PdfVisual},
    ids::{PaperId, PassageId},
};
use leptos::{ev::MouseEvent, html, prelude::*};

#[component]
pub fn CitedText(
    text: String,
    citations: Vec<CitationView>,
    #[prop(optional)] show_sources: bool,
) -> impl IntoView {
    let reader = Reader::new();
    let mut marker_labels = BTreeMap::new();
    for citation in &citations {
        marker_labels
            .entry(citation.marker.clone())
            .or_insert_with(|| citation_label(citation));
    }
    let sources = (show_sources && !citations.is_empty()).then(|| {
        let count = marker_labels.len();
        let mut seen = std::collections::BTreeSet::new();
        let links = citations.iter().filter(|c| seen.insert(&c.marker)).map(|c| view! {
            <button type="button" data-marker=c.marker.clone()>{citation_label(c)}</button>
        }).collect_view();
        view! {
            <details class="answer-sources">
                <summary>{if count == 1 { "1 citation".into() } else { format!("{count} citations") }}</summary>
                {links}
            </details>
        }
    });
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    let evidence = use_context::<WorkspaceEvidence>();

    view! {
        <div class="answer-text" on:click=move |_event| {
            #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
            if let Some(button) = browser::trigger(&_event)
                && let Some(marker) = button.get_attribute("data-marker")
                && let Some(citation) = citations.iter().find(|item| item.marker == marker)
            {
                if let Some(evidence) = evidence {
                    evidence.select(citation, button);
                } else {
                    reader.open(citation, browser::claim(&button), Some(button));
                }
            }
        }>
            <Markdown text marker_labels/>
            {sources}
        </div>
        <CitationReader reader/>
    }
}

/// One active passage per workspace, independent of the expanded PDF dialog.
#[derive(Clone, Copy)]
pub struct WorkspaceEvidence {
    pub(crate) selected: RwSignal<Option<CitationView>>,
    multiple: StoredValue<bool>,
    close: NodeRef<html::Button>,
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    trigger: StoredValue<Option<web_sys::HtmlElement>, LocalStorage>,
}

impl WorkspaceEvidence {
    pub(crate) fn new() -> Self {
        Self {
            selected: RwSignal::new(None),
            multiple: StoredValue::new(false),
            close: NodeRef::new(),
            #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
            trigger: StoredValue::new_local(None),
        }
    }

    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    fn select(self, citation: &CitationView, button: web_sys::HtmlElement) {
        self.clear(false);
        let _ = button.set_attribute("aria-pressed", "true");
        self.multiple
            .set_value(browser::adjacent(&button, true).is_some());
        self.trigger.set_value(Some(button));
        self.selected.set(Some(citation.clone()));
        request_animation_frame(move || {
            if let Some(button) = self.trigger.try_get_value().flatten()
                && let Some(close) = self.close.try_get_untracked().flatten()
            {
                // The mobile passage panel shrinks the transcript after the click.
                if let Ok(Some(thread)) = button.closest(".ask-thread") {
                    let bounds = thread.get_bounding_client_rect();
                    let marker = button.get_bounding_client_rect();
                    if marker.bottom() > bounds.bottom() || marker.top() < bounds.top() {
                        button.scroll_into_view_with_bool(false);
                    }
                }
                let _ = close.focus();
            }
        });
    }

    pub(crate) fn clear(self, restore_focus: bool) {
        self.selected.set(None);
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        self.trigger.update_value(|trigger| {
            if let Some(button) = trigger.take() {
                let _ = button.remove_attribute("aria-pressed");
                if restore_focus && button.is_connected() {
                    let _ = button.focus();
                }
            }
        });
        #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
        let _ = restore_focus;
    }

    fn step(self, forward: bool) {
        #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
        if let Some(button) = self.trigger.get_value()
            && let Some(next) = browser::adjacent(&button, forward)
        {
            let _ = next.focus();
            next.click();
        }
        #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
        let _ = forward;
    }
}

#[component]
pub(crate) fn EvidencePanel(evidence: WorkspaceEvidence, byline: Signal<String>) -> impl IntoView {
    let reader = Reader::new();
    view! {
        {move || evidence.selected.get().map(|citation| {
            let available = citation.paper_id.is_some() && citation.passage_id.is_some();
            let number = citation.marker.trim_start_matches('S').to_owned();
            let title = citation.paper_title.clone();
            let quote = citation.quote.clone();
            let page = citation.page.clone();
            let expand = move |_event: MouseEvent| {
                #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
                {
                    let claim = evidence.trigger.get_value().as_ref().and_then(browser::claim);
                    reader.open(&citation, claim, browser::trigger(&_event));
                }
            };
            view! {
                <section class="workspace-evidence" aria-label="Cited passage">
                    <div class="evidence-heading">
                        <span class="evidence-number">{number}</span>
                        <h3>{title}</h3>
                        <button class="icon-button" type="button" node_ref=evidence.close
                            title="Close citation" aria-label="Close citation"
                            on:click=move |_| evidence.clear(true)><Icon glyph=Glyph::Close/></button>
                    </div>
                    <div class="evidence-meta"><span>{move || byline.get()}</span><span>"p. "{page}</span></div>
                    <blockquote><mark>{quote}</mark></blockquote>
                    {(!available).then(|| view! {
                        <p>"Source removed. This excerpt was saved with the answer."</p>
                    })}
                    <div class="evidence-actions">
                        {available.then(|| view! {
                            <button type="button" class="expand-pdf" on:click=expand>
                                "Open PDF"<Icon glyph=Glyph::Fit/>
                            </button>
                        })}
                        {evidence.multiple.get_value().then(|| view! {
                        <button type="button" class="icon-button previous" aria-label="Previous citation"
                            title="Previous citation" on:click=move |_| evidence.step(false)><Icon glyph=Glyph::Chevron/></button>
                        <button type="button" class="icon-button next" aria-label="Next citation"
                            title="Next citation" on:click=move |_| evidence.step(true)><Icon glyph=Glyph::Chevron/></button>
                        })}
                    </div>
                </section>
            }
        })}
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

/// Comparison cells carry their own ordered passages, separate from the claim text.
#[component]
pub fn Citations(citations: Vec<CitationView>, claim: String) -> impl IntoView {
    let reader = Reader::new();
    let mut seen = std::collections::BTreeSet::new();
    let links = citations
        .into_iter()
        .filter(|citation| seen.insert(citation.marker.clone()))
        .enumerate()
        .map(|(index, citation)| {
            let number = index + 1;
            let label = format!("Citation {number} · {}", citation_source(&citation));
            let title = label.clone();
            let claim = claim.clone();
            let open = move |event: MouseEvent| {
                #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
                reader.open(&citation, Some(claim.clone()), browser::trigger(&event));
                #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
                let _ = (&event, &citation, &claim, reader);
            };
            view! {
                <button type="button" class="cite-chip" aria-label=label title=title on:click=open>{number}</button>
            }
        })
        .collect_view();
    view! {
        <span class="cell-citations">{links}</span>
        <CitationReader reader/>
    }
}

fn citation_label(citation: &CitationView) -> String {
    format!("{} · {}", citation.marker, citation_source(citation))
}

fn citation_source(citation: &CitationView) -> String {
    let removed = if citation.passage_id.is_none() {
        " · source removed"
    } else {
        ""
    };
    format!("{} · p. {}{removed}", citation.paper_title, citation.page)
}

#[component]
fn CitationReader(reader: Reader) -> impl IntoView {
    view! {
        <dialog class="citation-panel" aria-label="Cited passage" node_ref=reader.dialog
            on:close=move |_| reader.after_close()>
            <div class="citation-panel-header">
                <h3>"Cited passage"</h3>
                <button type="button" class="icon-button" aria-label="Close reader" title="Close reader"
                    autofocus on:click=move |_| reader.close()><Icon glyph=Glyph::Close/></button>
            </div>
            {move || reader.selected.get().map(|(citation, claim)| {
                let has_claim = claim.is_some();
                let source = citation.paper_id.zip(citation.passage_id);
                let image = PdfVisual::from_quote(&citation.quote).is_some();
                let first_page = citation.page.split(|ch: char| !ch.is_ascii_digit()).next()
                    .and_then(|page| page.parse::<u32>().ok()).filter(|page| *page > 0).unwrap_or(1);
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
                            {match source {
                                Some((paper, passage)) => view! {
                                    <CitationPreview reader paper passage first_page image/>
                                    <details class="citation-excerpt">
                                        <summary>"Saved excerpt"</summary>
                                        <blockquote>{citation.quote}</blockquote>
                                    </details>
                                }.into_any(),
                                None => view! {
                                    <blockquote>{citation.quote}</blockquote>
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

#[component]
fn CitationPreview(
    reader: Reader,
    paper: PaperId,
    passage: PassageId,
    first_page: u32,
    image: bool,
) -> impl IntoView {
    let extracted = RwSignal::new(false);
    let paper_url = format!("/papers/{paper}?passage={passage}");
    let zoom = preview_zoom();
    let (preview, secondary, preview_title, secondary_title) = if image {
        (
            format!("/files/region/{paper}/{passage}"),
            format!("/files/{paper}.pdf#page={first_page}&zoom={zoom}"),
            "Original image region",
            "Original PDF page",
        )
    } else {
        (
            format!("/files/preview/{paper}/{passage}#page={first_page}&zoom={zoom}"),
            format!("{paper_url}&view=passage"),
            "Cited PDF preview",
            "Extracted paper text",
        )
    };
    view! {
        <div class="citation-preview-controls">
            <button type="button" class="icon-button"
                aria-label=move || if extracted.get() { preview_title } else { secondary_title }
                title=move || if extracted.get() { preview_title } else { secondary_title }
                on:click=move |_| extracted.update(|value| *value = !*value)>
                {move || if extracted.get() { view! { <Icon glyph=Glyph::File/> } } else { view! { <Icon glyph=Glyph::Text/> } }}
            </button>
            <a class="icon-button" href=preview.clone() target="_blank" rel="noopener noreferrer"
                aria-label="Open preview in a new tab" title="Open preview in a new tab"><Icon glyph=Glyph::External/></a>
        </div>
        <iframe
            src=move || if extracted.get() { secondary.clone() } else { preview.clone() }
            title=move || if extracted.get() { secondary_title } else { preview_title }
            on:load=move |event| {
                #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
                reader.frame_keys.set_value(browser::frame_keys(reader, &event));
                #[cfg(not(all(target_arch = "wasm32", feature = "hydrate")))]
                let _ = (&event, reader);
            }
        />
    }
}

fn preview_zoom() -> u32 {
    #[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
    if let Some(width) = window().inner_width().ok().and_then(|width| width.as_f64()) {
        // Leave room for the dialog margins and a portrait PDF page.
        return ((width - 72.) / 8.5).clamp(25., 50.) as u32;
    }
    50
}

#[cfg(all(target_arch = "wasm32", feature = "hydrate"))]
mod browser {
    use super::*;
    use leptos::tachys::renderer::{RemoveEventHandler, dom::Dom};
    use wasm_bindgen::JsCast;
    use web_sys::{Element, Event, HtmlElement, HtmlIFrameElement, KeyboardEvent};

    pub(super) type FrameKeys = RemoveEventHandler<Element>;

    // Follow reading order and skip repeated markers for the same passage.
    pub(super) fn adjacent(button: &HtmlElement, forward: bool) -> Option<HtmlElement> {
        let answer = button.closest(".answer-text").ok()??;
        let chips = answer.query_selector_all("button.cite-chip").ok()?;
        let current = button.get_attribute("data-marker")?;
        let mut seen = std::collections::BTreeSet::new();
        let buttons: Vec<_> = (0..chips.length())
            .filter_map(|index| chips.item(index)?.dyn_into::<HtmlElement>().ok())
            .filter(|chip| {
                chip.get_attribute("data-marker")
                    .is_some_and(|id| seen.insert(id))
            })
            .collect();
        if buttons.len() < 2 {
            return None;
        }
        let index = buttons
            .iter()
            .position(|chip| chip.get_attribute("data-marker").as_ref() == Some(&current))?;
        let offset = if forward { 1 } else { buttons.len() - 1 };
        buttons.get((index + offset) % buttons.len()).cloned()
    }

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "ssr")]
    fn workspace_passage_keeps_saved_text_and_only_offers_available_actions() {
        let render = |available: bool| {
            Owner::new().with(|| {
                let evidence = WorkspaceEvidence::new();
                evidence.multiple.set_value(available);
                evidence.selected.set(Some(CitationView {
                    marker: "S4".into(),
                    paper_id: available.then_some(PaperId::new(1)),
                    passage_id: available.then_some(PassageId::new(2)),
                    paper_title: "Sample paper".into(),
                    page: "12".into(),
                    quote: "<em>Saved text</em>".into(),
                }));
                let byline = Signal::derive(|| "Author".to_owned());
                view! { <EvidencePanel evidence byline/> }.to_html()
            })
        };
        let live = render(true);
        assert!(live.contains("Open PDF") && live.contains("Next citation"));
        assert!(live.contains("Previous citation") && live.contains("Author"));
        let removed = render(false);
        assert!(removed.contains("Source removed"));
        assert!(!removed.contains("Open PDF") && !removed.contains("Next citation"));
        for panel in [live, removed] {
            assert!(panel.contains("Close citation") && panel.contains("Sample paper"));
            assert!(panel.contains("&lt;em&gt;Saved text") && !panel.contains("<em>Saved text"));
        }
    }

    #[test]
    fn citations_keep_the_title_in_the_accessible_label() {
        let citation = CitationView {
            marker: "S4".into(),
            paper_id: Some(PaperId::new(1)),
            passage_id: Some(PassageId::new(2)),
            paper_title: "Attention Is All You Need".into(),
            page: "1–2".into(),
            quote: "An example passage.".into(),
        };
        assert_eq!(
            citation_label(&citation),
            "S4 · Attention Is All You Need · p. 1–2"
        );
    }

    #[test]
    #[cfg(feature = "ssr")]
    fn only_chat_adds_collapsible_links_for_distinct_citations() {
        let citation = CitationView {
            marker: "S4".into(),
            paper_id: Some(PaperId::new(1)),
            passage_id: Some(PassageId::new(2)),
            paper_title: "Sample paper".into(),
            page: "1".into(),
            quote: "An example passage.".into(),
        };
        let html = Owner::new().with(|| {
            view! {
                <CitedText text="Claim [S4].".to_owned() citations=vec![citation.clone()]/>
            }
            .to_html()
        });
        assert!(html.contains("data-marker=\"S4\""));
        assert!(html.contains("aria-label=\"S4 · Sample paper · p. 1\">4</button>"));
        assert!(!html.contains("answer-sources"));
        let chat = Owner::new().with(|| view! {
            <CitedText text="Claim [S4].".to_owned() citations=vec![citation.clone(), citation] show_sources=true/>
        }.to_html());
        assert!(chat.contains("answer-sources"));
        assert!(chat.contains("1 citation"));
        assert_eq!(chat.matches("data-marker=\"S4\"").count(), 2);
    }

    #[test]
    #[cfg(feature = "ssr")]
    fn comparison_numbers_distinct_passages_in_cell_order() {
        let citations = [1, 9, 9, 10]
            .map(|id| CitationView {
                marker: format!("S{id}"),
                paper_id: Some(PaperId::new(1)),
                passage_id: Some(PassageId::new(id)),
                paper_title: "Sample".into(),
                page: id.to_string(),
                quote: "Evidence".into(),
            })
            .to_vec();
        let html = Owner::new()
            .with(|| view! { <Citations citations claim="Finding".to_owned()/> }.to_html());
        assert_eq!(html.matches("class=\"cite-chip\"").count(), 3);
        for (number, page) in [(1, 1), (2, 9), (3, 10)] {
            assert!(html.contains(&format!("Citation {number} · Sample · p. {page}")));
            assert!(html.contains(&format!(">{number}</button>")));
        }
    }
}
