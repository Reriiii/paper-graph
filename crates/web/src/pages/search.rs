//! Topic search controls and linked passage results.

use domain::{
    dto::{CharRange, PaperSummary, SearchHit},
    enums::PaperStatus,
    error::AppError,
    ids::{PaperId, TopicId},
    search::{SearchFilter, SearchMode, SearchResponse},
};
use leptos::{html, prelude::*};

use crate::api::{
    library::{PaperFilter, list_papers},
    search::search,
};

use super::use_route_id;

const RESULT_LIMIT: u32 = 50;

/// Shows the topic's search controls and the most recent results.
#[component]
pub(crate) fn SearchPage() -> impl IntoView {
    let route_id = use_route_id();
    view! {
        <section class="search-page">
            <h2>"Search"</h2>
            <For each=move || route_id.get() key=|id| *id let:id>
                <TopicSearch topic_id=TopicId::new(id)/>
            </For>
        </section>
    }
}

#[component]
fn TopicSearch(topic_id: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! { <p role="alert">"Search is unavailable."</p> }.into_any();
    }

    let papers = Resource::new_blocking(
        || (),
        move |()| {
            list_papers(
                topic_id,
                PaperFilter {
                    status: Some(PaperStatus::Ready),
                    ..Default::default()
                },
            )
        },
    );
    view! {
        <Suspense fallback=|| view! { <p role="status">"Loading search filters…"</p> }>
            {move || Suspend::new(async move {
                match papers.await {
                    Ok(papers) => view! { <SearchForm topic_id papers/> }.into_any(),
                    Err(error) => view! {
                        <p role="alert">{error.to_string()}</p>
                        <button type="button" on:click=move |_| papers.refetch()>"Reload search filters"</button>
                    }.into_any(),
                }
            })}
        </Suspense>
    }.into_any()
}

#[component]
fn SearchForm(topic_id: TopicId, papers: Vec<PaperSummary>) -> impl IntoView {
    let query = NodeRef::<html::Input>::new();
    let mode = NodeRef::<html::Select>::new();
    let paper = NodeRef::<html::Select>::new();
    let author = NodeRef::<html::Input>::new();
    let first_year = NodeRef::<html::Input>::new();
    let last_year = NodeRef::<html::Input>::new();
    let form_error = RwSignal::new(None::<AppError>);
    let search_action = Action::new(move |input: &(String, SearchMode, SearchFilter)| {
        let (query, mode, filter) = input.clone();
        async move { search(topic_id, query, mode, filter, RESULT_LIMIT).await }
    });
    let pending = search_action.pending();
    let options = papers
        .into_iter()
        .map(|paper| view! { <option value=paper.id.to_string()>{paper.title}</option> })
        .collect_view();
    view! {
        <form class="search-form" role="search" aria-label="Search paper passages" on:submit=move |event| {
            event.prevent_default();
            if pending.get_untracked() {
                return;
            }
            let (Some(query), Some(mode), Some(paper), Some(author), Some(first), Some(last)) =
                (query.get(), mode.get(), paper.get(), author.get(), first_year.get(), last_year.get())
            else { return };
            let year_range = match parse_year_range(&first.value(), &last.value()) {
                Ok(range) => range,
                Err(error) => {
                    form_error.set(Some(error));
                    return;
                }
            };
            let filter = SearchFilter {
                paper_ids: paper.value().parse::<i64>().ok().map(|id| vec![PaperId::new(id)]),
                author: Some(author.value()).filter(|name| !name.trim().is_empty()),
                year_range,
            };
            form_error.set(None);
            search_action.dispatch((
                query.value(),
                if mode.value() == "Keyword" { SearchMode::Keyword } else { SearchMode::Hybrid },
                filter,
            ));
        }>
            <div class="search-query">
                <label>
                    "Search terms"
                    <input type="search" node_ref=query maxlength="1000" required
                           aria-describedby="search-phrase-hint"/>
                </label>
                <label>
                    "Mode"
                    <select node_ref=mode>
                        <option value="Hybrid">"Hybrid"</option>
                        <option value="Keyword">"Keyword"</option>
                    </select>
                </label>
                <button type="submit" disabled=move || pending.get()>"Search"</button>
            </div>
            <p id="search-phrase-hint" class="search-location">"Use quotation marks to search for an exact phrase."</p>
            <fieldset class="search-filters">
                <legend>"Filters"</legend>
                <label>
                    "Paper"
                    <select node_ref=paper>
                        <option value="">"All papers"</option>
                        {options}
                    </select>
                </label>
                <label>"Author name starts with" <input type="text" node_ref=author/></label>
                <label>"From year" <input type="number" step="1" node_ref=first_year/></label>
                <label>"To year" <input type="number" step="1" node_ref=last_year/></label>
            </fieldset>
        </form>
        <div aria-live="polite" aria-busy=move || if pending.get() { "true" } else { "false" }>
            {move || if let Some(error) = form_error.get() {
                view! { <p role="alert">{error.to_string()}</p> }.into_any()
            } else if pending.get() {
                view! { <p role="status">"Searching…"</p> }.into_any()
            } else {
                match search_action.value().get() {
                    Some(Ok(response)) => view! { <SearchResults response/> }.into_any(),
                    Some(Err(error)) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
                    None => ().into_any(),
                }
            }}
        </div>
    }
}

fn parse_year_range(first: &str, last: &str) -> Result<Option<(i32, i32)>, AppError> {
    let parse = |value: &str, default| {
        if value.is_empty() {
            Ok(default)
        } else {
            value
                .parse::<i32>()
                .map_err(|_| AppError::validation("Year", "Enter a whole number."))
        }
    };
    if first.is_empty() && last.is_empty() {
        return Ok(None);
    }
    let first = parse(first, i32::MIN)?;
    let last = parse(last, i32::MAX)?;
    if first > last {
        return Err(AppError::validation(
            "Year",
            "The start year must come before or equal the end year.",
        ));
    }
    Ok(Some((first, last)))
}

#[component]
fn SearchResults(response: SearchResponse) -> impl IntoView {
    let empty = response.hits.is_empty();
    let hits = response
        .hits
        .into_iter()
        .map(|hit| view! { <PassageResult hit/> })
        .collect_view();
    view! {
        {response.degraded.then(|| view! {
            <p role="status">"Semantic search is unavailable. Showing keyword results."</p>
        })}
        {if empty {
            view! { <p>"No passages matched your search."</p> }.into_any()
        } else {
            view! { <ol class="search-results" aria-label="Matching passages">{hits}</ol> }.into_any()
        }}
    }
}

#[component]
fn PassageResult(hit: SearchHit) -> impl IntoView {
    let href = format!("/papers/{}?passage={}", hit.paper_id, hit.passage_id);
    let location = hit.section.map_or_else(
        || format!("Page {}", hit.page_start),
        |section| format!("Page {} · {section}", hit.page_start),
    );
    view! {
        <li>
            <h3><a href=href>{hit.paper_title}</a></h3>
            <p class="search-location">{location}</p>
            <p class="search-snippet">{highlighted_text(&hit.snippet, hit.highlights)}</p>
        </li>
    }
}

fn highlighted_text(snippet: &str, highlights: Vec<CharRange>) -> impl IntoView + use<> {
    let mut chars = snippet.chars();
    let mut offset = 0;
    let mut parts = Vec::with_capacity(highlights.len().saturating_mul(2) + 1);
    for range in highlights {
        if range.start >= offset && range.end > range.start {
            let before = chars
                .by_ref()
                .take(range.start - offset)
                .collect::<String>();
            let matched = chars
                .by_ref()
                .take(range.end - range.start)
                .collect::<String>();
            parts.push(before.into_any());
            parts.push(view! { <mark>{matched}</mark> }.into_any());
            offset = range.end;
        }
    }
    parts.push(chars.collect::<String>().into_any());
    parts
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use domain::ids::PassageId;

    use super::*;

    #[test]
    fn search_result_escapes_source_text_and_links_to_its_passage() {
        let hit = SearchHit {
            passage_id: PassageId::new(17),
            paper_id: PaperId::new(42),
            paper_title: "Paper <title>".into(),
            page_start: 3,
            section: Some("Results".into()),
            snippet: "Café <u>vector</u>".into(),
            highlights: vec![CharRange { start: 8, end: 14 }],
            score: 1.,
        };

        let html = view! { <PassageResult hit/> }.to_html();

        assert!(html.contains("href=\"/papers/42?passage=17\""), "{html}");
        assert!(html.contains("Paper &lt;title&gt;"), "{html}");
        assert!(html.contains("Page 3 · Results"), "{html}");
        assert!(html.contains("&lt;u&gt;"), "{html}");
        assert!(html.contains("<mark>vector</mark>"), "{html}");
        assert!(!html.contains("<u>"), "{html}");
    }
}
