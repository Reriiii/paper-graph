//! Notebook pages and the shared topic header.

mod library;
mod paper;
mod topics;
mod workspace;

pub(crate) use library::LibraryPage;
pub(crate) use paper::PaperPage;
pub(crate) use topics::TopicsPage;
pub(crate) use workspace::WorkspacePage;

use leptos::prelude::*;
use leptos_router::{
    components::{A, Outlet},
    hooks::{use_location, use_params_map},
};

use crate::{
    api::library::list_topics,
    components::icon::{Glyph, Icon},
};

/// Renders the topic heading and navigation around its selected tab.
#[component]
pub(crate) fn TopicPage() -> impl IntoView {
    let topic_id = use_route_id();
    let pathname = use_location().pathname;

    view! {
        <Show when=move || topic_id.get().is_some() fallback=|| view! {
            <MissingPage title="Topic not found"/>
        }>
            <header class="page-heading topic-heading">
                <TopicHeading topic_id/>
            </header>
            <Show when=move || pathname.with(|path| matches!(topic_tool(path), "library" | "graph" | "search" | "notes"))>
                <TopicTabs topic_id/>
            </Show>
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
    let compact = RwSignal::new(false);
    let tabs = [
        ("", "Back to Chat", Glyph::Chat),
        ("library", "Library", Glyph::Library),
        ("search", "Search", Glyph::Search),
        ("graph", "Graph", Glyph::Graph),
        ("notes", "Notes", Glyph::Note),
    ];

    view! {
        <nav class="topic-tabs" aria-label="Topic navigation" class:compact=move || compact.get()>
            <button type="button" class="icon-button" aria-label="Navigation labels"
                title=move || if compact.get() { "Show navigation labels" } else { "Hide navigation labels" }
                aria-expanded=move || (!compact.get()).to_string()
                on:click=move |_| compact.update(|value| *value = !*value)>
                <Icon glyph=Glyph::Panel/>
            </button>
            {tabs.into_iter().map(|(slug, label, glyph)| {
                let href = move || topic_id.get().map(|id| {
                    if slug.is_empty() { format!("/topics/{id}") } else { format!("/topics/{id}/{slug}") }
                });
                let current = move || pathname.with(|path| (topic_tool(path) == slug).then_some("page"));
                view! {
                    <a href=href aria-current=current aria-label=label title=label>
                        <Icon glyph/><span>{if slug.is_empty() { "Chat" } else { label }}</span>
                    </a>
                }
            }).collect_view()}
        </nav>
    }
}

fn topic_tool(path: &str) -> &str {
    path.trim_matches('/').split('/').nth(2).unwrap_or_default()
}

mod ask;

mod graph;
mod graph_evidence;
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
        <section class="missing-page">
            <h1>{title}</h1>
            <p>"Check the address or return to the topic list."</p>
            <A href="/"><Icon glyph=Glyph::Back/>"Back to topics"</A>
        </section>
    }
}

pub(crate) fn use_route_id() -> Memo<Option<i64>> {
    let params = use_params_map();
    Memo::new(move |_| params.with(|params| params.get_str("id")?.parse::<i64>().ok()))
}
