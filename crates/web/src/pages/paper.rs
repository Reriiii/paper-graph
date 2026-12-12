//! The paper detail page (T060 replaces this placeholder).

use leptos::prelude::*;

use super::{MissingPage, use_route_id};

/// Shows a paper's details and passages.
#[component]
pub(crate) fn PaperPage() -> impl IntoView {
    let paper_id = use_route_id();

    view! {
        <Show when=move || paper_id.get().is_some() fallback=|| view! {
            <MissingPage title="Paper not found"/>
        }>
            <h1>"Paper " {move || paper_id.get()}</h1>
            <p class="page-story">"User stories 1, 2, and 4"</p>
            <p>"Read paper metadata, references, extracted passages, and the original PDF."</p>
        </Show>
    }
}
