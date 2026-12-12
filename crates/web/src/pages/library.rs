//! The topic library page (T059 replaces this placeholder).

use leptos::prelude::*;

/// Shows the topic library, including at the topic's index route.
#[component]
pub(crate) fn LibraryPage() -> impl IntoView {
    view! {
        <h2>"Library"</h2>
        <p class="page-story">"User story 1"</p>
        <p>"Upload, import, and manage papers in this topic."</p>
    }
}
