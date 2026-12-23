//! Topic search controls and linked passage results.

use domain::{
    dto::{CharRange, PaperSummary, SearchHit},
    enums::{JobStage, PaperStatus},
    error::AppError,
    ids::{PaperId, PassageId, TopicId},
    search::{SearchFilter, SearchMode, SearchResponse},
};
use leptos::{html, prelude::*};
use leptos_router::hooks::use_query_map;

use crate::{
    api::{
        library::{PaperFilter, list_papers},
        search::search,
    },
    components::icon::{Glyph, Icon},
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
        move |()| async move {
            let mut papers = list_papers(topic_id, PaperFilter::default()).await?;
            papers.retain(|paper| {
                paper.status == PaperStatus::Ready
                    || (paper.status == PaperStatus::Processing
                        && matches!(
                            paper.stage,
                            Some(
                                JobStage::Metadata
                                    | JobStage::Embed
                                    | JobStage::References
                                    | JobStage::Connect
                            )
                        ))
            });
            Ok::<_, AppError>(papers)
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
    let keyword_only =
        use_query_map().with_untracked(|query| query.get_str("mode") == Some("keyword"));
    let query = NodeRef::<html::Input>::new();
    let mode = NodeRef::<html::Select>::new();
    let paper = NodeRef::<html::Select>::new();
    let author = NodeRef::<html::Input>::new();
    let first_year = NodeRef::<html::Input>::new();
    let last_year = NodeRef::<html::Input>::new();
    let filters = NodeRef::<html::Details>::new();
    let restored = RwSignal::new(None::<SearchResponse>);
    let form_error = RwSignal::new(None::<AppError>);
    let search_action = Action::new(move |input: &(String, SearchMode, SearchFilter)| {
        let (query, mode, filter) = input.clone();
        async move { search(topic_id, query, mode, filter, RESULT_LIMIT).await }
    });
    let pending = search_action.pending();
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        let Some(snapshot) = browser::restore(topic_id) else {
            return;
        };
        let (
            Some(query),
            Some(mode),
            Some(paper),
            Some(author),
            Some(first),
            Some(last),
            Some(filters),
        ) = (
            query.get_untracked(),
            mode.get_untracked(),
            paper.get_untracked(),
            author.get_untracked(),
            first_year.get_untracked(),
            last_year.get_untracked(),
            filters.get_untracked(),
        )
        else {
            return;
        };
        query.set_value(&snapshot.query);
        mode.set_value(&snapshot.mode);
        paper.set_value(&snapshot.paper);
        author.set_value(&snapshot.author);
        first.set_value(&snapshot.first_year);
        last.set_value(&snapshot.last_year);
        filters.set_open(snapshot.filters_open);
        restored.set(Some(snapshot.response));
        browser::restore_position(snapshot.passage, snapshot.scroll_x, snapshot.scroll_y);
    });
    let save_result_position = Callback::new(move |_passage: PassageId| {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        {
            let (
                Some(query),
                Some(mode),
                Some(paper),
                Some(author),
                Some(first),
                Some(last),
                Some(filters),
            ) = (
                query.get_untracked(),
                mode.get_untracked(),
                paper.get_untracked(),
                author.get_untracked(),
                first_year.get_untracked(),
                last_year.get_untracked(),
                filters.get_untracked(),
            )
            else {
                return;
            };
            let Some(response) = search_action
                .value()
                .get_untracked()
                .and_then(Result::ok)
                .or_else(|| restored.get_untracked())
            else {
                return;
            };
            browser::save(browser::Snapshot {
                topic: topic_id,
                query: query.value(),
                mode: mode.value(),
                paper: paper.value(),
                author: author.value(),
                first_year: first.value(),
                last_year: last.value(),
                filters_open: filters.open(),
                response,
                passage: _passage,
                scroll_x: window().scroll_x().unwrap_or_default(),
                scroll_y: window().scroll_y().unwrap_or_default(),
            });
        }
    });
    let options = papers
        .into_iter()
        .map(|paper| {
            let title = if paper.status == PaperStatus::Processing {
                format!("{} (indexing · keyword only)", paper.title)
            } else {
                paper.title
            };
            view! { <option value=paper.id.to_string()>{title}</option> }
        })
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
            restored.set(None);
            search_action.dispatch((
                query.value(),
                if mode.value() == "Keyword" { SearchMode::Keyword } else { SearchMode::Hybrid },
                filter,
            ));
        }>
            <div class="search-query">
                <label>
                    <span class="sr-only">"Search terms"</span>
                    <input type="search" node_ref=query maxlength="1000" required placeholder="Search passages in this topic…"
                           aria-describedby="search-phrase-hint"/>
                </label>
                <label>
                    <span class="sr-only">"Mode"</span>
                    <select node_ref=mode>
                        <option value="Hybrid" selected=!keyword_only>"Keyword + semantic"</option>
                        <option value="Keyword" selected=keyword_only>"Keyword only"</option>
                    </select>
                </label>
                <button type="submit" class="icon-button" aria-label="Search" title="Search"
                    disabled=move || pending.get()><Icon glyph=Glyph::Search/></button>
            </div>
            <p id="search-phrase-hint" class="search-location">"Use quotes for an exact phrase."</p>
            <details class="search-options" node_ref=filters>
                <summary class="filter-summary"><Icon glyph=Glyph::Filter/>"Filters"</summary>
                <fieldset class="search-filters" aria-label="Filter matching passages">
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
            </details>
        </form>
        <div aria-live="polite" aria-busy=move || if pending.get() { "true" } else { "false" }>
            {move || if let Some(error) = form_error.get() {
                view! { <p role="alert">{error.to_string()}</p> }.into_any()
            } else if pending.get() {
                view! { <p role="status">"Searching…"</p> }.into_any()
            } else {
                match search_action.value().get() {
                    Some(Ok(response)) => view! { <SearchResults response on_open=save_result_position/> }.into_any(),
                    Some(Err(error)) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
                    None => restored.get().map(|response| view! {
                        <SearchResults response on_open=save_result_position/>
                    }).into_any(),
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

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use super::*;
    use serde::{Deserialize, Serialize};
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{FocusOptions, HtmlElement};

    #[derive(Serialize, Deserialize)]
    pub(super) struct Snapshot {
        pub topic: TopicId,
        pub query: String,
        pub mode: String,
        pub paper: String,
        pub author: String,
        pub first_year: String,
        pub last_year: String,
        pub filters_open: bool,
        pub response: SearchResponse,
        pub passage: PassageId,
        pub scroll_x: f64,
        pub scroll_y: f64,
    }

    // Use the individual history entry so Back restores results without model or server work.
    pub(super) fn save(snapshot: Snapshot) {
        if let (Ok(history), Ok(data)) = (window().history(), serde_json::to_string(&snapshot)) {
            let _ = history.replace_state(&JsValue::from_str(&data), "");
        }
    }

    pub(super) fn restore(topic: TopicId) -> Option<Snapshot> {
        let json = window().history().ok()?.state().ok()?.as_string()?;
        let snapshot = serde_json::from_str::<Snapshot>(&json).ok()?;
        (snapshot.topic == topic).then_some(snapshot)
    }

    pub(super) fn restore_position(passage: PassageId, x: f64, y: f64) {
        request_animation_frame(move || {
            if let Some(link) = document()
                .get_element_by_id(&format!("search-result-{passage}"))
                .and_then(|link| link.dyn_into::<HtmlElement>().ok())
            {
                let options = FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = link.focus_with_options(&options);
                window().scroll_to_with_x_and_y(x, y);
            }
        });
    }
}

#[component]
fn SearchResults(response: SearchResponse, on_open: Callback<PassageId>) -> impl IntoView {
    let empty = response.hits.is_empty();
    let hits = response
        .hits
        .into_iter()
        .map(|hit| view! { <PassageResult hit on_open/> })
        .collect_view();
    view! {
        {response.degraded.then(|| view! {
            <p role="status">"Semantic search or reranking is unavailable. Showing the available matches."</p>
        })}
        {response.relaxed.then(|| view! {
            <p role="status">"No exact match. Showing passages with related keywords or different accents."</p>
        })}
        {if empty {
            view! { <p>"No passages matched your search."</p> }.into_any()
        } else {
            view! { <ol class="search-results" aria-label="Matching passages">{hits}</ol> }.into_any()
        }}
    }
}

#[component]
fn PassageResult(
    hit: SearchHit,
    #[prop(optional)] on_open: Option<Callback<PassageId>>,
) -> impl IntoView {
    let passage = hit.passage_id;
    let href = format!("/papers/{}?passage={}", hit.paper_id, hit.passage_id);
    let location = hit.section.map_or_else(
        || format!("Page {}", hit.page_start),
        |section| format!("Page {} · {section}", hit.page_start),
    );
    view! {
        <li>
            <h3><a id=format!("search-result-{passage}") href=href on:click=move |event| {
                if !event.default_prevented()
                    && !event.alt_key() && !event.ctrl_key() && !event.meta_key() && !event.shift_key()
                    && let Some(on_open) = on_open
                {
                    on_open.run(passage);
                }
            }>{hit.paper_title}</a></h3>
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
