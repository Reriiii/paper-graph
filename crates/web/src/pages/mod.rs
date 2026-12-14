//! Notebook pages and the shared layout for topic tabs.

mod library;
mod paper;
mod topics;

pub(crate) use library::LibraryPage;
pub(crate) use paper::PaperPage;
pub(crate) use topics::TopicsPage;

use leptos::prelude::*;
use leptos_router::{
    components::{A, Outlet},
    hooks::{use_location, use_params_map},
};

use crate::api::library::list_topics;

/// Renders the topic heading and navigation around its selected tab.
#[component]
pub(crate) fn TopicPage() -> impl IntoView {
    let topic_id = use_route_id();

    view! {
        <Show when=move || topic_id.get().is_some() fallback=|| view! {
            <MissingPage title="Topic not found"/>
        }>
            <header class="page-heading topic-heading">
                <A href="/" exact=true attr:class="back-link">
                    <span aria-hidden="true">"←"</span> " All topics"
                </A>
                <TopicHeading topic_id/>
            </header>
            <TopicTabs topic_id/>
            <Outlet/>
        </Show>
    }
}

#[component]
fn TopicHeading(topic_id: Memo<Option<i64>>) -> impl IntoView {
    let fallback = move || format!("Topic {}", topic_id.get().unwrap_or_default());
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! { <h1>{fallback}</h1> }.into_any();
    }

    let topics = Resource::new_blocking(|| (), |()| list_topics());
    view! {
        <Suspense fallback=move || view! { <h1>{fallback}</h1> }>
            {move || topics.with(|result| {
                let topic = result.as_ref()?.as_ref().ok()?.iter()
                    .find(|topic| Some(topic.id.get()) == topic_id.get())?;
                Some((topic.name.to_string(), topic.description.clone()))
            }).map_or_else(
                || view! { <h1>{fallback()}</h1> }.into_any(),
                |(name, description)| view! {
                    <h1>{name}</h1>
                    {description.map(|description| view! { <p>{description}</p> })}
                }.into_any(),
            )}
        </Suspense>
    }
    .into_any()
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

mod ask;
pub(crate) use ask::AskPage;

mod graph;
pub(crate) use graph::GraphPage;

mod search;
pub(crate) use search::SearchPage;

mod notes;
pub(crate) use notes::NotesPage;

mod settings;
pub(crate) use settings::SettingsPage;

/// Shows a friendly fallback when no route matches.
#[component]
pub(crate) fn NotFoundPage() -> impl IntoView {
    view! { <MissingPage title="Page not found"/> }
}

#[component]
pub(crate) fn MissingPage(title: &'static str) -> impl IntoView {
    view! {
        <h1>{title}</h1>
        <p>"Check the address or return to the topic list."</p>
        <A href="/">"Back to topics"</A>
    }
}

pub(crate) fn use_route_id() -> Memo<Option<i64>> {
    let params = use_params_map();
    Memo::new(move |_| params.with(|params| params.get_str("id")?.parse::<i64>().ok()))
}
