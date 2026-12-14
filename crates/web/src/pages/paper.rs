//! Bibliographic details, references, and the extracted-text reader.

use domain::{
    dto::{CharRange, PageText, PaperDetail, PaperText},
    enums::PaperStatus,
    error::AppError,
    ids::{PaperId, PassageId},
};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::{MissingPage, use_route_id};
use crate::api::library::{get_paper, get_paper_text};
use crate::components::icon::{Glyph, Icon};

/// Shows a paper's details and opens the passage selected in the URL.
#[component]
pub(crate) fn PaperPage() -> impl IntoView {
    let paper_id = use_route_id();
    let query = use_query_map();
    let embedded = move || {
        query.with(|q| q.get_str("view") == Some("passage") && q.get_str("passage").is_some())
    };
    let pdf_unavailable = move || query.with(|q| q.get_str("pdf") == Some("unavailable"));

    view! {
        <div class:paper-embedded=embedded>
        <Show when=move || paper_id.get().is_some() fallback=|| view! {
            <MissingPage title="Paper not found"/>
        }>
            {
                let paper = Resource::new(
                    move || (paper_id.get(), query.with(|query| query.get("passage"))),
                    |(id, passage)| async move {
                        let id = id.map(PaperId::new).ok_or_else(|| AppError::not_found("paper"))?;
                        let detail = get_paper(id).await?;
                        let text = load_text(&detail, passage.as_deref()).await;
                        Ok((detail, text, passage.is_some()))
                    },
                );
                view! {
                    <Suspense fallback=|| view! {
                        <p role="status">"Loading paper…"</p>
                    }>
                        {move || paper.get().map(|result| match result {
                            Ok((detail, text, _)) if embedded() => view! {
                                <EmbeddedPassage text paper=detail.summary.id has_pdf=detail.has_pdf
                                    pdf_unavailable=pdf_unavailable()/>
                            }.into_any(),
                            Ok((detail, text, passage_requested)) => {
                                view! { <PaperView detail text passage_requested/> }.into_any()
                            }
                            Err(AppError::NotFound { .. }) => {
                                view! { <MissingPage title="Paper not found"/> }.into_any()
                            }
                            Err(error) => view! {
                                <h1>"Paper"</h1>
                                <p role="alert">{error.to_string()}</p>
                            }.into_any(),
                        })}
                    </Suspense>
                }
            }
        </Show>
        </div>
    }
}

#[component]
fn EmbeddedPassage(
    text: Result<PaperText, AppError>,
    paper: PaperId,
    has_pdf: bool,
    pdf_unavailable: bool,
) -> impl IntoView {
    let cited_page = text.as_ref().ok().and_then(|text| {
        split_pages(&text.pages, text.highlight.as_ref())
            .into_iter()
            .find(|page| !page.marked.is_empty())
            .map(|page| page.number)
    });
    let original = match cited_page {
        Some(page) => format!("/files/{paper}.pdf#page={page}"),
        None => format!("/files/{paper}.pdf"),
    };
    view! {
        <section aria-label="Extracted paper text" tabindex="0">
            {pdf_unavailable.then(|| view! {
                <p class="citation-preview-notice" role="status">
                    {if has_pdf { "The PDF highlight is unavailable. The cited text is shown below." }
                        else { "The original PDF is unavailable. The cited text is shown below." }}
                    {has_pdf.then(|| view! {
                        " " <a href=original target="_blank" rel="noopener noreferrer">"Open original PDF"</a>
                    })}
                </p>
            })}
            <ExtractedPages text/>
        </section>
    }
}

#[component]
pub(super) fn ExtractedPages(text: Result<PaperText, AppError>) -> impl IntoView {
    match text {
        Ok(text) if !text.pages.is_empty() => {
            let pages = split_pages(&text.pages, text.highlight.as_ref());
            render_pages(pages, true).into_any()
        }
        Ok(_) => view! { <p>"Extracted text is unavailable."</p> }.into_any(),
        Err(error) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
    }
}

async fn load_text(detail: &PaperDetail, passage: Option<&str>) -> Result<PaperText, AppError> {
    let passage = passage
        .map(str::parse::<PassageId>)
        .transpose()
        .map_err(|_| AppError::validation("Passage", "Use a valid passage ID."))?;
    if detail.summary.status == PaperStatus::MetadataOnly && passage.is_none() {
        return Ok(PaperText {
            pages: Vec::new(),
            highlight: None,
        });
    }
    get_paper_text(detail.summary.id, passage).await
}

#[component]
fn PaperView(
    detail: PaperDetail,
    text: Result<PaperText, AppError>,
    passage_requested: bool,
) -> impl IntoView {
    let PaperDetail {
        summary,
        doi,
        arxiv_id,
        has_pdf,
        topics,
        references,
        ..
    } = detail;
    let id = summary.id;
    let authors = (!summary.authors.is_empty()).then(|| summary.authors.join(", "));
    let status = match summary.status {
        PaperStatus::MetadataOnly => "Metadata only".into(),
        PaperStatus::Processing => match summary.stage {
            Some(stage) => format!("Processing ({})", stage.as_str()),
            None => "Processing".into(),
        },
        PaperStatus::Ready => "Ready".into(),
        PaperStatus::Failed => "Failed".into(),
    };
    let upload_link = topics.first().map(|topic| {
        let name = topic.name.as_str();
        (
            format!("/topics/{}/library", topic.id),
            format!("Upload a PDF in {name}"),
        )
    });
    let topics = topics
        .into_iter()
        .map(|topic| view! {
            <li><a href=format!("/topics/{}/library", topic.id)>{topic.name.to_string()}</a></li>
        })
        .collect_view();
    let references = references
        .into_iter()
        .map(|reference| {
            let raw_text = reference.raw_text;
            view! {
                <li>
                    {match reference.matched_paper_id {
                        Some(id) => view! { <a href=format!("/papers/{id}")>{raw_text}</a> }.into_any(),
                        None => raw_text.into_any(),
                    }}
                </li>
            }
        })
        .collect_view();

    let pages = text
        .as_ref()
        .ok()
        .map(|text| split_pages(&text.pages, text.highlight.as_ref()))
        .unwrap_or_default();
    let selected_page = pages
        .iter()
        .find(|page| !page.marked.is_empty())
        .map(|page| page.number);
    let pdf_url = format!("/files/{id}.pdf");
    let pdf_page_link = selected_page.map(|page| {
        view! {
            <a href=format!("{pdf_url}#page={page}") target="_blank" rel="noopener noreferrer">
                {format!("Open PDF at page {page}")}
            </a>
        }
    });
    let text_error = text.as_ref().err().map(|error| {
        view! {
            <p role="alert">{error.to_string()}</p>
            {passage_requested.then(|| view! {
                <p><a href=format!("/papers/{id}")>"View paper without the passage selection"</a></p>
            })}
        }
    });
    let paper_text = if pages.is_empty() && summary.status == PaperStatus::MetadataOnly {
        view! {
            <p>"This paper has no extracted text yet."</p>
            <p>
                {match upload_link {
                    Some((href, label)) => view! { <a href=href>{label}</a> }.into_any(),
                    None => view! { <a href="/">"Find a topic library to upload the PDF"</a> }.into_any(),
                }}
            </p>
        }.into_any()
    } else if pages.is_empty() && text.is_ok() {
        view! { <p>"Extracted text is unavailable."</p> }.into_any()
    } else {
        render_pages(pages, false).into_any()
    };

    view! {
        <article class="paper-detail">
            <header>
                <h1>{summary.title}</h1>
                {authors.map(|authors| view! { <p class="paper-authors">{authors}</p> })}
                <div class="paper-links">
                    {summary.year.map(|year| view! { <span>{year}</span> })}
                    {doi.map(|doi| view! {
                        <a href=doi_href(&doi) target="_blank" rel="noopener noreferrer">
                            {format!("DOI {doi}")}
                        </a>
                    })}
                    {arxiv_id.map(|id| view! {
                        <a href=format!("https://arxiv.org/abs/{id}") target="_blank" rel="noopener noreferrer">
                            {format!("arXiv {id}")}
                        </a>
                    })}
                </div>
                <p class="paper-status" aria-live="polite">
                    <span class="paper-status-label">{status}</span>
                    {summary.failure_reason.map(|reason| view! { <span>{reason}</span> })}
                </p>
                {has_pdf.then(|| view! {
                    <div class="paper-links">
                        <a class="primary-link" href=pdf_url target="_blank" rel="noopener noreferrer">"Open PDF"<Icon glyph=Glyph::External/></a>
                        {pdf_page_link}
                    </div>
                })}
            </header>
            <nav class="paper-contents" aria-label="On this paper">
                {summary.abstract_text.is_some().then(|| view! {
                    <a href="#paper-abstract" target="_self">"Abstract"</a>
                })}
                <a href="#paper-references" target="_self">"References"</a>
                <a href="#paper-text" target="_self">"Extracted text"</a>
                <a href="#paper-topics" target="_self">"Topics"</a>
            </nav>
            {summary.abstract_text.map(|abstract_text| view! {
                <section>
                    <h2 id="paper-abstract" tabindex="-1">"Abstract"</h2>
                    <p class="paper-prose">{abstract_text}</p>
                </section>
            })}
            <section>
                <h2 id="paper-references" tabindex="-1">"References"</h2>
                {if references.is_empty() {
                    view! { <p>"No references available."</p> }.into_any()
                } else {
                    view! { <ol class="paper-references" role="list">{references}</ol> }.into_any()
                }}
            </section>
            <section>
                <h2 id="paper-text" tabindex="-1">"Extracted text"</h2>
                {text_error}
                {paper_text}
            </section>
            <section>
                <h2 id="paper-topics" tabindex="-1">"Topics"</h2>
                {if topics.is_empty() {
                    view! { <p>"This paper is in no topics."</p> }.into_any()
                } else {
                    view! { <ul class="paper-topics">{topics}</ul> }.into_any()
                }}
            </section>
        </article>
    }
}

fn doi_href(doi: &str) -> String {
    // Keep URL delimiters in a DOI suffix as literal identifier characters.
    let path = doi
        .replace('%', "%25")
        .replace('?', "%3F")
        .replace('#', "%23")
        .replace('\\', "%5C");
    format!("https://doi.org/{path}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PageSegments<'a> {
    number: u32,
    before: &'a str,
    marked: &'a str,
    after: &'a str,
}

fn split_pages<'a>(pages: &'a [PageText], highlight: Option<&CharRange>) -> Vec<PageSegments<'a>> {
    pages
        .iter()
        .map(|page| {
            let (before, marked, after) = highlight
                .and_then(|range| {
                    // char_start already accounts for the separators between pages.
                    let start = range.start.saturating_sub(page.char_start);
                    let end = range.end.saturating_sub(page.char_start);
                    if start >= end {
                        return None;
                    }
                    let mut boundaries = page.text.char_indices();
                    let (start_byte, _) = boundaries.nth(start)?;
                    let end_byte = boundaries
                        .nth(end - start - 1)
                        .map_or(page.text.len(), |(byte, _)| byte);
                    Some((
                        page.text.get(..start_byte)?,
                        page.text.get(start_byte..end_byte)?,
                        page.text.get(end_byte..)?,
                    ))
                })
                .unwrap_or((&page.text, "", ""));
            PageSegments {
                number: page.page,
                before,
                marked,
                after,
            }
        })
        .collect()
}

fn render_pages(pages: Vec<PageSegments<'_>>, embedded: bool) -> impl IntoView + use<> {
    let first_mark = pages
        .iter()
        .find(|page| !page.marked.is_empty())
        .map(|page| page.number);
    pages
        .into_iter()
        .map(|page| render_page(page, first_mark == Some(page.number), embedded))
        .collect_view()
}

fn render_page(page: PageSegments<'_>, first_mark: bool, _embedded: bool) -> impl IntoView + use<> {
    let mark = (!page.marked.is_empty()).then(|| {
        let node = NodeRef::<leptos::html::Mark>::new();
        #[cfg(feature = "hydrate")]
        if first_mark {
            Effect::new(move |_| {
                if let Some(mark) = node.get() {
                    request_animation_frame(move || {
                        if !mark.is_connected() {
                            return;
                        }
                        if _embedded {
                            // Scroll the frame without moving the claim or close button in the parent dialog.
                            let frame = window();
                            let height = frame.inner_height().ok().and_then(|value| value.as_f64());
                            let bounds = mark.get_bounding_client_rect();
                            if let Some(height) = height
                                && (bounds.top() < 0.0 || bounds.bottom() > height)
                            {
                                frame.scroll_by_with_x_and_y(0.0, bounds.top() - height / 4.0);
                            }
                        } else {
                            mark.scroll_into_view();
                        }
                    });
                }
            });
        }
        view! {
            <mark id=first_mark.then_some("selected-passage") node_ref=node>{page.marked.to_owned()}</mark>
        }
    });
    let before = page.before.to_owned();
    let after = page.after.to_owned();
    view! {
        <section class="paper-text-page">
            <h3>{format!("Page {}", page.number)}</h3>
            <p class="paper-prose">
                {if before.is_empty() && mark.is_none() { "No text on this page.".into() } else { before }}
                {mark}
                {after}
            </p>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_unicode_across_pages_with_separators_and_an_empty_page() {
        let pages = [
            PageText {
                page: 1,
                text: "Aé\n\n雪".into(),
                char_start: 0,
            },
            PageText {
                page: 2,
                text: String::new(),
                char_start: 5,
            },
            PageText {
                page: 3,
                text: "🚀 B".into(),
                char_start: 7,
            },
        ];

        assert_eq!(
            split_pages(&pages, Some(&CharRange { start: 1, end: 8 })),
            [
                PageSegments {
                    number: 1,
                    before: "A",
                    marked: "é\n\n雪",
                    after: ""
                },
                PageSegments {
                    number: 2,
                    before: "",
                    marked: "",
                    after: ""
                },
                PageSegments {
                    number: 3,
                    before: "",
                    marked: "🚀",
                    after: " B"
                },
            ],
        );
    }

    #[test]
    fn skips_ranges_outside_page_text_or_with_no_width() {
        let pages = [PageText {
            page: 2,
            text: "é雪".into(),
            char_start: 3,
        }];
        let unmarked = [PageSegments {
            number: 2,
            before: "é雪",
            marked: "",
            after: "",
        }];
        assert_eq!(split_pages(&pages, None), unmarked);
        for range in [
            CharRange { start: 0, end: 3 },
            CharRange { start: 5, end: 7 },
            CharRange { start: 4, end: 4 },
            CharRange { start: 4, end: 3 },
        ] {
            assert_eq!(split_pages(&pages, Some(&range)), unmarked);
        }
        assert_eq!(
            split_pages(
                &pages,
                Some(&CharRange {
                    start: 4,
                    end: usize::MAX
                })
            ),
            [PageSegments {
                number: 2,
                before: "é",
                marked: "雪",
                after: ""
            }],
        );
    }
}
