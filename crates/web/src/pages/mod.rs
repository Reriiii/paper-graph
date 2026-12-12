//! Placeholder pages and the shared layout for topic tabs.

use leptos::prelude::*;
use leptos_router::{
    components::{A, Outlet},
    hooks::{use_location, use_params_map},
};

/// Lists the research topics in the workspace.
#[component]
pub(crate) fn TopicsPage() -> impl IntoView {
    view! {
        <h1>"Topics"</h1>
        <p class="page-story">"User story 1"</p>
        <p>"Create, rename, and delete topics to organize your research."</p>
    }
}

/// Renders the topic heading and navigation around its selected tab.
#[component]
pub(crate) fn TopicPage() -> impl IntoView {
    let topic_id = use_route_id();

    view! {
        <Show when=move || topic_id.get().is_some() fallback=|| view! {
            <MissingPage title="Topic not found"/>
        }>
            <h1>"Topic " {move || topic_id.get()}</h1>
            <TopicTabs topic_id/>
            <Outlet/>
        </Show>
    }
}

#[component]
fn TopicTabs(topic_id: Memo<Option<i64>>) -> impl IntoView {
    let pathname = use_location().pathname;
    let tabs = [
        ("library", "Library"),
        ("ask", "Ask"),
        ("graph", "Graph"),
        ("search", "Search"),
        ("notes", "Notes"),
    ];

    view! {
        <nav class="topic-tabs" aria-label="Topic navigation">
            {tabs.into_iter().map(|(slug, label)| {
                let href = move || topic_id.get().map(|id| format!("/topics/{id}/{slug}"));
                let current = move || pathname.with(|path| {
                    // The index at /topics/{id} displays the Library tab too.
                    let tab = path.trim_matches('/').split('/').nth(2).unwrap_or("library");
                    (tab == slug).then_some("page")
                });
                view! { <a href=href aria-current=current>{label}</a> }
            }).collect_view()}
        </nav>
    }
}

/// Shows the topic library, including at the topic's index route.
#[component]
pub(crate) fn LibraryPage() -> impl IntoView {
    view! {
        <h2>"Library"</h2>
        <p class="page-story">"User story 1"</p>
        <p>"Upload, import, and manage papers in this topic."</p>
    }
}

/// Shows the topic's question and answer workspace.
#[component]
pub(crate) fn AskPage() -> impl IntoView {
    view! {
        <h2>"Ask"</h2>
        <p class="page-story">"User story 2"</p>
        <p>"Ask questions about your papers and follow citations back to their sources."</p>
    }
}

/// Shows the topic's paper connections.
#[component]
pub(crate) fn GraphPage() -> impl IntoView {
    view! {
        <h2>"Graph"</h2>
        <p class="page-story">"User story 3"</p>
        <p>"Explore and manage how papers in this topic connect."</p>
    }
}

/// Shows the topic's passage search.
#[component]
pub(crate) fn SearchPage() -> impl IntoView {
    view! {
        <h2>"Search"</h2>
        <p class="page-story">"User story 4"</p>
        <p>"Find passages in this topic with keyword or hybrid search."</p>
    }
}

/// Shows the topic's saved notes and analysis actions.
#[component]
pub(crate) fn NotesPage() -> impl IntoView {
    view! {
        <h2>"Notes"</h2>
        <p class="page-story">"User story 5"</p>
        <p>"Summarize and compare papers, review the topic, and find saved notes."</p>
    }
}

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

/// Shows the application's model settings and usage.
#[component]
pub(crate) fn SettingsPage() -> impl IntoView {
    view! {
        <h1>"Settings & Usage"</h1>
        <p class="page-story">"FR-033 and FR-034"</p>
        <p>"Configure models and a monthly budget, check API key status, and review usage."</p>
    }
}

/// Shows a friendly fallback when no route matches.
#[component]
pub(crate) fn NotFoundPage() -> impl IntoView {
    view! { <MissingPage title="Page not found"/> }
}

#[component]
fn MissingPage(title: &'static str) -> impl IntoView {
    view! {
        <h1>{title}</h1>
        <p>"Check the address or return to the topic list."</p>
        <A href="/">"Back to topics"</A>
    }
}

fn use_route_id() -> Memo<Option<i64>> {
    let params = use_params_map();
    Memo::new(move |_| params.with(|params| params.get_str("id")?.parse::<i64>().ok()))
}
