//! The topic list page (T058 replaces this placeholder).

use leptos::prelude::*;

/// Lists the research topics in the workspace.
#[component]
pub(crate) fn TopicsPage() -> impl IntoView {
    view! {
        <h1>"Topics"</h1>
        <p class="page-story">"User story 1"</p>
        <p>"Create, rename, and delete topics to organize your research."</p>
    }
}
