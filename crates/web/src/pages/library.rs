//! The topic's paper library and ingestion controls.

use std::{collections::BTreeMap, sync::Arc};

use domain::{
    dto::{ImportResult, PaperSummary, UploadResult},
    enums::{JobStage, PaperStatus},
    error::{AppError, ENCRYPTED_PDF_MESSAGE},
    ids::{PaperId, TopicId},
};
use leptos::{html, prelude::*};

use crate::{
    api::library::{
        PaperFilter, add_paper_to_topic, delete_paper, get_paper_text, import_identifier,
        list_papers, remove_paper_from_topic, reprocess_paper, retry_paper, update_paper_metadata,
    },
    components::icon::{Glyph, Icon},
};

use super::{paper::ExtractedPages, use_route_id};

type Papers = BTreeMap<PaperId, Arc<PaperSummary>>;

#[derive(Clone, Copy)]
struct TopicReuse {
    topic_id: TopicId,
    papers: RwSignal<Papers>,
    refresh: Callback<()>,
}

const STATUSES: [PaperStatus; 4] = [
    PaperStatus::Processing,
    PaperStatus::Ready,
    PaperStatus::MetadataOnly,
    PaperStatus::Failed,
];

/// Shows the full-page topic library.
#[component]
pub(crate) fn LibraryPage() -> impl IntoView {
    let route_id = use_route_id();
    view! {
        <section class="library-page" aria-labelledby="library-heading">
            <h2 id="library-heading">"Library"</h2>
            <For each=move || route_id.get() key=|id| *id let:id>
                <TopicLibrary topic_id=TopicId::new(id)/>
            </For>
        </section>
    }
}

#[component]
fn TopicLibrary(topic_id: TopicId) -> impl IntoView {
    // A standalone shell render has no request state or async server runtime.
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! { <p role="alert">"The library is unavailable."</p> }.into_any();
    }

    let initial = load_topic_sources(topic_id);
    view! {
        <Suspense fallback=|| view! { <p role="status">"Loading papers…"</p> }>
            {move || Suspend::new(async move {
                let sources = TopicSources::new(topic_id, initial.await);
                view! { <LibraryContent sources/> }
            })}
        </Suspense>
    }
    .into_any()
}

fn index_papers(papers: Vec<PaperSummary>) -> Papers {
    papers
        .into_iter()
        .map(|paper| (paper.id, Arc::new(paper)))
        .collect()
}

pub(super) fn load_topic_sources(
    topic_id: TopicId,
) -> Resource<Result<Vec<PaperSummary>, AppError>> {
    Resource::new_blocking(
        || (),
        move |()| list_papers(topic_id, PaperFilter::default()),
    )
}

#[derive(Clone, Copy)]
pub(super) struct TopicSources {
    reuse: TopicReuse,
    error: RwSignal<Option<String>>,
}

impl TopicSources {
    pub(super) fn new(topic_id: TopicId, initial: Result<Vec<PaperSummary>, AppError>) -> Self {
        let (initial, error) = match initial {
            Ok(initial) => (initial, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let papers = RwSignal::new(index_papers(initial));
        let refresh_error = RwSignal::new(error);
        // Serialize refreshes and discard snapshots overtaken by a mutation or live update.
        let revision = RwSignal::new(0_u64);
        let reload = Action::new(move |_: &()| async move {
            while let Some(start) = revision.try_get_untracked() {
                let result = list_papers(topic_id, PaperFilter::default()).await;
                match revision.try_get_untracked() {
                    None => break,
                    Some(current) if current != start => continue,
                    Some(_) => {}
                }
                match result {
                    Ok(list) => {
                        papers.set(index_papers(list));
                        refresh_error.set(None);
                    }
                    Err(error) => refresh_error.set(Some(error.to_string())),
                }
                break;
            }
        });
        let refresh = Callback::new(move |()| {
            revision.update(|value| *value = value.wrapping_add(1));
            if !reload.pending().get_untracked() {
                reload.dispatch(());
            }
        });

        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        browser::watch_status(topic_id, papers, refresh, revision, reload.pending());

        Self {
            reuse: TopicReuse {
                topic_id,
                papers,
                refresh,
            },
            error: refresh_error,
        }
    }

    pub(super) fn ready(self) -> Memo<Vec<PaperId>> {
        Memo::new(move |_| {
            self.reuse.papers.with(|papers| {
                papers
                    .values()
                    .filter(|paper| paper.status == PaperStatus::Ready)
                    .map(|paper| paper.id)
                    .collect()
            })
        })
    }

    pub(super) fn title(self, id: PaperId) -> Option<String> {
        self.reuse
            .papers
            .with(|papers| papers.get(&id).map(|paper| paper.title.clone()))
    }

    pub(super) fn count(self) -> usize {
        self.reuse.papers.with(BTreeMap::len)
    }

    pub(super) fn byline(self, id: PaperId) -> String {
        self.reuse.papers.with(|papers| {
            let Some(paper) = papers.get(&id) else {
                return String::new();
            };
            let author = first_author(paper);
            let year = paper.year.map(|year| year.to_string());
            [author, year]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ")
        })
    }
}

fn first_author(paper: &PaperSummary) -> Option<String> {
    match paper.authors.as_slice() {
        [] => None,
        [author] => Some(author.clone()),
        [author, ..] => Some(format!("{author} et al.")),
    }
}

#[derive(Clone, Copy)]
pub(super) struct ScopeControls {
    pub cited: Signal<Option<PaperId>>,
    pub selected: Signal<Vec<PaperId>>,
    pub all_ready: Signal<bool>,
    pub locked: Signal<bool>,
    pub saving: Signal<bool>,
    pub error: Signal<String>,
    pub select: Callback<(PaperId, bool)>,
    pub select_all: Callback<()>,
}

type SourcePreview = RwSignal<Option<(PaperId, NodeRef<html::Button>)>>;

#[component]
pub(super) fn LibraryContent(
    sources: TopicSources,
    #[prop(optional_no_strip)] scope: Option<ScopeControls>,
) -> impl IntoView {
    let TopicReuse {
        topic_id,
        papers,
        refresh,
    } = sources.reuse;
    let refresh_error = sources.error;
    let open_intake =
        papers.with_untracked(BTreeMap::is_empty) && refresh_error.with_untracked(Option::is_none);
    let intake = NodeRef::<html::Details>::new();
    let upload_field = NodeRef::<html::Input>::new();
    let open_uploader = Callback::new(move |()| {
        if let Some(intake) = intake.get_untracked() {
            intake.set_open(true);
        }
        if let Some(field) = upload_field.get_untracked() {
            let _ = field.focus();
        }
    });
    let reuse = sources.reuse;
    let preview: SourcePreview = RwSignal::new(None);
    let close_preview = Callback::new(move |()| {
        let current = preview.get_untracked();
        preview.set(None);
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        if let Some((_, trigger)) = current {
            request_animation_frame(move || {
                if let Some(button) = trigger.try_get_untracked().flatten() {
                    let _ = button.focus();
                }
            });
        }
        #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
        let _ = current;
    });
    view! {
        <div hidden=move || preview.with(Option::is_some)>
        <details class="library-intake" open=open_intake node_ref=intake>
            <summary title="Add papers">
                <Icon glyph=Glyph::Add/>
                <span>"Add papers"</span>
                <span class="library-methods">"PDF, DOI, or arXiv ID"</span>
                <span class="disclosure-chevron" aria-hidden="true"></span>
            </summary>
            <div class="library-intake-body">
                <PdfUpload target=UploadTarget::Topic(topic_id) refresh reuse upload_field
                    enabled=Signal::derive(|| true) pending=RwSignal::new(false)/>
                <IdentifierImport reuse/>
            </div>
        </details>
        <div aria-live="polite">
            {move || refresh_error.get().map(|error| view! {
                <p>{error}</p>
                <button type="button" on:click=move |_| refresh.run(())>"Reload papers"</button>
            })}
        </div>
        <div class="library-collection">
            {scope.map(|scope| view! {
                <div class="source-scope">
                    <button type="button" class="icon-button" aria-pressed=move || scope.all_ready.get().to_string()
                        disabled=move || scope.locked.get()
                        aria-label="All ready sources" title="Use all ready sources"
                        on:click=move |_| scope.select_all.run(())><Icon glyph=Glyph::SelectAll/></button>
                    <p role="status" class:sr-only=move || !scope.saving.get()>{move || {
                        if scope.saving.get() { "Updating sources…" }
                        else if scope.all_ready.get() { "Check papers to narrow the scope." }
                        else { "Using checked papers." }
                    }}</p>
                    <p role="alert" hidden=move || scope.error.with(String::is_empty)>{move || scope.error.get()}</p>
                </div>
            })}
            <PaperList topic_id papers refresh open_uploader scope preview=scope.map(|_| preview)/>
        </div>
        </div>
        <For each=move || preview.get().map(|(paper, _)| paper) key=|id| *id let:id>
            <SourceReader paper=id title=Signal::derive(move || sources.title(id)) close_preview/>
        </For>
    }
}

#[component]
fn SourceReader(
    paper: PaperId,
    title: Signal<Option<String>>,
    close_preview: Callback<()>,
) -> impl IntoView {
    let back = NodeRef::<html::Button>::new();
    let text = Resource::new(|| (), move |()| get_paper_text(paper, None));
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        if let Some(button) = back.get() {
            let _ = button.focus();
        }
    });

    view! {
        <section class="source-reader" aria-label="Extracted paper text" on:keydown=move |event| {
            if event.key() == "Escape" {
                event.prevent_default();
                close_preview.run(());
            }
        }>
            <header class="source-reader-header">
                <button type="button" class="icon-button" node_ref=back
                    aria-label="Back to sources" title="Back to sources"
                    on:click=move |_| close_preview.run(())><Icon glyph=Glyph::Back/></button>
                <h3>{move || title.get().unwrap_or_else(|| "Paper".to_owned())}</h3>
                <a class="icon-button" href=paper_href(paper) aria-label="Paper details" title="Paper details">
                    <Icon glyph=Glyph::File/>
                </a>
            </header>
            <Suspense fallback=|| view! { <p role="status">"Loading extracted text…"</p> }>
                {move || text.get().map(|text| view! { <ExtractedPages text/> })}
            </Suspense>
        </section>
    }
}

#[component]
fn IdentifierImport(reuse: TopicReuse) -> impl IntoView {
    let identifier = NodeRef::<html::Input>::new();
    let import = Action::new(move |value: &String| {
        let value = value.trim().to_owned();
        async move {
            let result = import_identifier(reuse.topic_id, value).await;
            if matches!(result, Ok(ImportResult::Accepted { .. })) {
                reuse.refresh.try_run(());
            }
            result
        }
    });
    let pending = import.pending();
    view! {
        <form class="library-import" on:submit=move |event| {
            event.prevent_default();
            if !pending.get_untracked() && let Some(input) = identifier.get() {
                import.dispatch(input.value());
            }
        }>
            <label for="library-identifier">"Import DOI or arXiv ID"</label>
            <div class="library-actions">
                <input id="library-identifier" type="text" node_ref=identifier required
                    placeholder="10.1234/example" spellcheck="false"/>
                <button type="submit" disabled=move || pending.get()>
                    {move || if pending.get() { "Importing…" } else { "Import" }}
                </button>
            </div>
            <div class="library-notice" aria-live="polite">
                {move || if pending.get() {
                    Some(view! { <p>"Importing…"</p> }.into_any())
                } else {
                    import.value().get().map(|result| import_feedback(result, reuse))
                }}
            </div>
        </form>
    }
}

fn import_feedback(result: Result<ImportResult, AppError>, reuse: TopicReuse) -> AnyView {
    view! {
        <p>
            {match result {
                Ok(ImportResult::Accepted { paper_id, status: PaperStatus::MetadataOnly }) => view! {
                    "Metadata only. A PDF could not be retrieved for "
                    <a href=paper_href(paper_id)>"this paper"</a>
                    ". Open its actions menu and choose Attach PDF to add the full text."
                }.into_any(),
                Ok(ImportResult::Accepted { paper_id, .. }) => view! {
                    "Queued. " <a href=paper_href(paper_id)>"Open paper"</a>
                }.into_any(),
                Ok(ImportResult::Duplicate { existing }) => view! {
                    {duplicate_paper(existing, Some(reuse))}
                }.into_any(),
                Err(error) => error.to_string().into_any(),
            }}
        </p>
    }.into_any()
}

fn duplicate_paper(existing: PaperId, reuse: Option<TopicReuse>) -> impl IntoView {
    view! {
        "Duplicate. " <a href=paper_href(existing)>"Existing paper"</a>
        {reuse.map(|topic| view! { <ReusePaper existing topic/> })}
    }
}

#[component]
fn ReusePaper(existing: PaperId, topic: TopicReuse) -> impl IntoView {
    let member = Memo::new(move |_| topic.papers.with(|papers| papers.contains_key(&existing)));
    let add = Action::new(move |_: &()| async move {
        add_paper_to_topic(existing, topic.topic_id).await?;
        topic.refresh.try_run(());
        Ok::<_, AppError>(())
    });
    let pending = add.pending();
    view! {
        " "
        <Show when=move || !member.get() fallback=|| "Already in this topic.">
            <button type="button" disabled=move || pending.get()
                on:click=move |_| { add.dispatch(()); }>"Reuse in this topic"</button>
            {move || if pending.get() {
                Some("Adding paper…".to_owned())
            } else {
                add.value().get().and_then(Result::err).map(|error| error.to_string())
            }}
        </Show>
    }
}

fn status_label(status: PaperStatus) -> &'static str {
    match status {
        PaperStatus::Processing => "Processing",
        PaperStatus::Ready => "Ready",
        PaperStatus::MetadataOnly => "Metadata only",
        PaperStatus::Failed => "Failed",
    }
}

fn stage_label(stage: JobStage) -> &'static str {
    match stage {
        JobStage::Extract => "Extracting text",
        JobStage::Metadata => "Reading metadata",
        JobStage::Chunk => "Preparing passages",
        JobStage::Embed => "Indexing passages",
        JobStage::References => "Matching references",
        JobStage::Connect => "Finding connections",
    }
}

fn paper_href(id: PaperId) -> String {
    format!("/papers/{id}")
}

fn matches_filter(paper: &PaperSummary, status: Option<PaperStatus>, search: &str) -> bool {
    status.is_none_or(|status| paper.status == status)
        && (search.is_empty()
            || paper.title.to_lowercase().contains(search)
            || paper
                .authors
                .iter()
                .any(|name| name.to_lowercase().contains(search)))
}

#[component]
fn PaperList(
    topic_id: TopicId,
    papers: RwSignal<Papers>,
    refresh: Callback<()>,
    open_uploader: Callback<()>,
    scope: Option<ScopeControls>,
    preview: Option<SourcePreview>,
) -> impl IntoView {
    let status = RwSignal::new(None::<PaperStatus>);
    let search = RwSignal::new(String::new());
    let search_field = NodeRef::<html::Input>::new();
    let visible = Memo::new(move |_| {
        let status = status.get();
        let search = search.with(|value| value.trim().to_lowercase());
        papers.with(|papers| {
            papers
                .values()
                .filter(|paper| matches_filter(paper, status, &search))
                .map(|paper| paper.id)
                .collect::<Vec<_>>()
        })
    });
    view! {
        <details class="source-filters" hidden=move || papers.with(BTreeMap::is_empty)>
            <summary class="icon-button" aria-label="Filter sources" title="Filter sources">
                <Icon glyph=Glyph::Filter/>
                {scope.is_none().then(|| view! { <span>{move || if status.get().is_some() || search.with(|s| !s.trim().is_empty()) { "Filters applied" } else { "Filters" }}</span> })}
            </summary>
            <div class="library-filters">
            <label>
                "Filter by title or author"
                <input type="search" node_ref=search_field prop:value=move || search.get()
                    on:input=move |event| search.set(event_target_value(&event))/>
            </label>
            <label>
                "Filter by status"
                <select prop:value=move || status.get().map_or("", |status| status.as_str())
                    on:change=move |event| status.set(event_target_value(&event).parse().ok())>
                    <option value="">"All statuses"</option>
                    {STATUSES.map(|status| view! {
                        <option value=status.as_str()>{status_label(status)}</option>
                    }).collect_view()}
                </select>
            </label>
        </div>
        </details>
        <p class="library-count" role="status" class:sr-only=move || scope.is_some() && visible.with(Vec::len) == papers.with(BTreeMap::len)
            hidden=move || papers.with(BTreeMap::is_empty)>
            {move || {
                let total = papers.with(BTreeMap::len);
                let matched = visible.with(Vec::len);
                if matched != total {
                    format!("{matched} of {total} {}", if total == 1 { "paper" } else { "papers" })
                } else if total == 1 {
                    "1 paper".to_owned()
                } else {
                    format!("{total} papers")
                }
            }}
        </p>
        <Show when=move || papers.with(BTreeMap::is_empty)>
            <div class="library-empty">
                <span class="document-mark" aria-hidden="true"></span>
                <h3>"This topic has no papers yet."</h3>
                <p>"Uploaded and imported papers will appear here."</p>
            </div>
        </Show>
        <Show when=move || !papers.with(BTreeMap::is_empty) && visible.with(Vec::is_empty)>
            <div class="library-empty">
                <p>"No papers match these filters."</p>
                <button type="button" on:click=move |_| {
                    search.set(String::new());
                    status.set(None);
                    if let Some(field) = search_field.get_untracked() {
                        let _ = field.focus();
                    }
                }>"Clear filters"</button>
            </div>
        </Show>
        <ul class="library-papers">
            <For each=move || visible.get() key=|id| *id let:id>
                <PaperRow topic_id id paper=Memo::new(move |_| papers.with(|list| list.get(&id).cloned())) refresh open_uploader scope preview/>
            </For>
        </ul>
    }
}

#[derive(Clone)]
enum PaperMutation {
    Retry,
    Reprocess,
    Remove(Removal),
    Edit(MetadataPatch),
}

#[derive(Clone, Copy)]
enum Removal {
    Topic,
    Library,
}

impl Removal {
    fn label(self) -> &'static str {
        match self {
            Self::Topic => "Remove from topic",
            Self::Library => "Delete from library",
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            Self::Topic => "Remove this paper from this topic? It stays in your library.",
            Self::Library => "Permanently delete this paper and its PDF from all topics?",
        }
    }
}

#[component]
fn PaperRow(
    topic_id: TopicId,
    id: PaperId,
    paper: Memo<Option<Arc<PaperSummary>>>,
    refresh: Callback<()>,
    open_uploader: Callback<()>,
    scope: Option<ScopeControls>,
    preview: Option<SourcePreview>,
) -> impl IntoView {
    let editing = RwSignal::new(false);
    let confirmation = RwSignal::new(None::<Removal>);
    let mutate = Action::new(move |change: &PaperMutation| {
        let change = change.clone();
        async move {
            let message = match change {
                PaperMutation::Retry => {
                    retry_paper(id).await?;
                    "Retry queued."
                }
                PaperMutation::Reprocess => {
                    reprocess_paper(id).await?;
                    "Reprocessing queued."
                }
                PaperMutation::Remove(Removal::Topic) => {
                    remove_paper_from_topic(id, topic_id).await?;
                    "Removed from topic."
                }
                PaperMutation::Remove(Removal::Library) => {
                    delete_paper(id).await?;
                    "Deleted from library."
                }
                PaperMutation::Edit(patch) => {
                    update_paper_metadata(
                        id,
                        patch.title,
                        patch.authors,
                        patch.year,
                        patch.abstract_text,
                    )
                    .await?;
                    editing.try_set(false);
                    "Metadata saved."
                }
            };
            confirmation.try_set(None);
            refresh.try_run(());
            Ok::<_, AppError>(message)
        }
    });
    let pending = mutate.pending();
    let uploading = RwSignal::new(false);
    let busy = Signal::derive(move || pending.get() || uploading.get());
    let status = Memo::new(move |_| paper.with(|paper| paper.as_ref().map(|paper| paper.status)));
    let title = move || paper.with(|paper| paper.as_ref().map(|paper| paper.title.clone()));
    let choice_field = NodeRef::<html::Input>::new();
    let encrypted = move || {
        paper.with(|paper| {
            paper
                .as_ref()
                .is_some_and(|paper| paper.failure_reason.as_deref() == Some(ENCRYPTED_PDF_MESSAGE))
        })
    };
    view! {
        <li class="library-paper" class:is-cited=move || scope.is_some_and(|controls| controls.cited.get() == Some(id))>
            <h3>
                {if let Some(preview) = preview {
                    let trigger = NodeRef::<html::Button>::new();
                    view! {
                        <button class="source-title" type="button" node_ref=trigger title=title
                            on:click=move |_| preview.set(Some((id, trigger)))>
                            <svg class="paper-sheet" viewBox="0 0 27 36" aria-hidden="true">
                                <rect width="27" height="36" rx="1.5" fill="currentColor"/>
                                <path stroke="#35373a" stroke-width="1.3" d="M5 5h17M8 8h11"/>
                                <path stroke="#707478" stroke-width=".65" d="M6 12h15m-15 2h15m-15 2h12M4 20h9m2 0h8M4 22h9m2 0h8M4 24h7m4 0h8M4 26h9m2 0h6M4 28h9m2 0h8M4 30h6m5 0h8"/>
                            </svg>
                            <span>{title}</span>
                        </button>
                    }.into_any()
                } else {
                    view! { <a href=paper_href(id)><Icon glyph=Glyph::File/>{title}</a> }.into_any()
                }}
            </h3>
            {scope.map(|scope| view! {
                <Show when=move || status.get() == Some(PaperStatus::Ready)>
                    <label class="source-choice">
                        <input type="checkbox" node_ref=choice_field
                            aria-label=move || paper.with(|paper| paper.as_ref().map(|paper| format!("Use {} in chat", paper.title)))
                            disabled=move || scope.locked.get()
                            prop:checked=move || scope.selected.with(|ids| ids.contains(&id))
                            on:change=move |event| {
                                let checked = event_target_checked(&event);
                                if let Some(field) = choice_field.get_untracked() {
                                    field.set_checked(scope.selected.with_untracked(|ids| ids.contains(&id)));
                                }
                                scope.select.run((id, checked));
                            }/>
                        <span>"Use in chat"</span>
                    </label>
                </Show>
            })}
            {move || paper.with(|paper| {
                let paper = paper.as_ref()?;
                let author = first_author(paper);
                let year = paper.year;
                if author.is_none() && year.is_none() {
                    return None;
                }

                let multiple_authors = paper.authors.len() > 1;
                let byline = view! {
                    {author.map(|author| {
                        let tooltip = author.clone();
                        view! { <span class="library-byline-name" title=tooltip>{author}</span> }
                    })}
                    {year.map(|year| view! { <span class="library-byline-year">{year}</span> })}
                };
                Some(if multiple_authors {
                    view! {
                        <details class="library-byline">
                            <summary>
                                {byline}
                                <span class="sr-only">"View more authors"</span>
                                <span class="library-byline-toggle"><Icon glyph=Glyph::Chevron/></span>
                            </summary>
                            <p class="library-byline-full">{paper.authors.join(", ")}</p>
                        </details>
                    }.into_any()
                } else {
                    view! { <p class="library-byline">{byline}</p> }.into_any()
                })
            })}
            <div class="library-status" aria-live="polite">
                {move || paper.with(|paper| paper.as_ref().map(|paper| view! {
                    <span class="library-badge" data-status=paper.status.as_str()>
                        {status_label(paper.status)}
                    </span>
                    {match paper.status {
                        PaperStatus::Processing => paper.stage.map(stage_label).map(str::to_owned),
                        PaperStatus::Failed => Some(paper.failure_reason.clone()
                            .unwrap_or_else(|| "Processing failed. Try again.".into())),
                        _ => None,
                    }}
                }))}
            </div>
            <Show when=move || status.get() == Some(PaperStatus::Failed)>
                {move || if encrypted() {
                    view! {
                        <button type="button" disabled=move || busy.get()
                            on:click=move |_| open_uploader.run(())>"Add unlocked PDF"</button>
                    }.into_any()
                } else {
                    view! {
                        <button type="button" disabled=move || busy.get()
                            on:click=move |_| { mutate.dispatch(PaperMutation::Retry); }>"Retry"</button>
                    }.into_any()
                }}
            </Show>
            <details class="paper-actions" name="library-paper-actions">
                <summary aria-label=move || paper.with(|paper| paper.as_ref()
                    .map(|paper| format!("Manage paper {}", paper.title)))>
                    <Icon glyph=Glyph::More/><span class="sr-only">"Manage paper"</span>
                </summary>
                <div class="library-actions">
                    <button type="button" disabled=move || busy.get() || editing.get()
                        on:click=move |_| editing.set(true)>
                        "Edit metadata"
                    </button>
                    <Show when=move || status.get() == Some(PaperStatus::Ready)>
                        <button type="button" disabled=move || busy.get()
                            on:click=move |_| { mutate.dispatch(PaperMutation::Reprocess); }>"Reprocess"</button>
                    </Show>
                    { [Removal::Topic, Removal::Library].map(|kind| view! {
                        <button type="button" disabled=move || busy.get()
                            on:click=move |_| confirmation.set(Some(kind))>{kind.label()}</button>
                    }).collect_view() }
                </div>
                <PdfUpload target=UploadTarget::Paper(id) refresh pending=uploading blocked=pending.into()
                    enabled=Signal::derive(move || status.get() == Some(PaperStatus::MetadataOnly))/>
                {move || confirmation.get().map(|kind| view! {
                    <div class="library-confirm">
                        <p role="alert">{kind.prompt()}</p>
                        <div class="library-actions">
                            <button type="button" disabled=move || busy.get()
                                on:click=move |_| { mutate.dispatch(PaperMutation::Remove(kind)); }>
                                {match kind { Removal::Topic => "Confirm removal", Removal::Library => "Confirm deletion" }}
                            </button>
                            <button type="button" disabled=move || pending.get()
                                on:click=move |_| confirmation.set(None)>"Cancel"</button>
                        </div>
                    </div>
                })}
                <Show when=move || editing.get()>
                    {move || paper.get_untracked().map(|initial| view! {
                        <MetadataForm initial mutate busy
                            on_cancel=Callback::new(move |()| editing.set(false))/>
                    })}
                </Show>
            </details>
            <div class="library-notice" aria-live="polite">
                {move || if pending.get() {
                    Some("Saving changes…".to_owned())
                } else {
                    mutate.value().get().map(|result| result.map_or_else(|e| e.to_string(), str::to_owned))
                }}
            </div>
        </li>
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct MetadataPatch {
    title: Option<String>,
    authors: Option<Vec<String>>,
    year: Option<i32>,
    abstract_text: Option<String>,
}

impl MetadataPatch {
    fn from_form(
        initial: &PaperSummary,
        title: String,
        authors: &str,
        year: &str,
        abstract_text: String,
    ) -> Result<Self, AppError> {
        let original_authors = initial.authors.iter().flat_map(|name| author_lines(name));
        let authors = (!author_lines(authors).eq(original_authors))
            .then(|| author_lines(authors).map(str::to_owned).collect());
        let year = if year.trim().is_empty() && initial.year.is_none() {
            None
        } else {
            Some(
                year.trim()
                    .parse::<i32>()
                    .map_err(|_| AppError::validation("year", "Enter a whole publication year."))?,
            )
        };
        // The browser strips line breaks from text inputs and uses LF in textareas.
        let original_title = initial
            .title
            .chars()
            .filter(|ch| !matches!(ch, '\r' | '\n'));
        let original_abstract = initial.abstract_text.as_deref().unwrap_or_default();
        let abstract_changed = abstract_text != original_abstract
            && abstract_text != original_abstract.replace("\r\n", "\n").replace('\r', "\n");
        Ok(Self {
            title: (!title.chars().eq(original_title)).then_some(title),
            authors,
            year: year.filter(|year| Some(*year) != initial.year),
            abstract_text: abstract_changed.then_some(abstract_text),
        })
    }
}

fn author_lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\r', '\n'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
}

#[component]
fn MetadataForm(
    initial: Arc<PaperSummary>,
    mutate: Action<PaperMutation, Result<&'static str, AppError>>,
    busy: Signal<bool>,
    on_cancel: Callback<()>,
) -> impl IntoView {
    let title = NodeRef::<html::Input>::new();
    let authors = NodeRef::<html::Textarea>::new();
    let year = NodeRef::<html::Input>::new();
    let abstract_text = NodeRef::<html::Textarea>::new();
    let form_error = RwSignal::new(None::<String>);
    let original = Arc::clone(&initial);
    view! {
        <form class="library-editor" on:submit=move |event| {
            event.prevent_default();
            if busy.get_untracked() {
                return;
            }
            let (Some(title), Some(authors), Some(year), Some(abstract_text)) =
                (title.get(), authors.get(), year.get(), abstract_text.get())
            else { return };
            match MetadataPatch::from_form(&original, title.value(), &authors.value(), &year.value(), abstract_text.value()) {
                Ok(patch) if patch == MetadataPatch::default() => form_error.set(Some("No metadata changes to save.".into())),
                Ok(patch) => {
                    form_error.set(None);
                    mutate.dispatch(PaperMutation::Edit(patch));
                }
                Err(error) => form_error.set(Some(error.to_string())),
            }
        }>
            <p>"Automatic updates will preserve the fields you change."</p>
            <fieldset disabled=move || busy.get()>
                <legend>"Edit paper metadata"</legend>
                <label>"Title" <input type="text" required node_ref=title value=initial.title.clone()/></label>
                <label>"Authors (one per line)" <textarea rows="3" node_ref=authors>{initial.authors.join("\n")}</textarea></label>
                <label>"Publication year" <input type="number" step="1" required=initial.year.is_some()
                    node_ref=year value=initial.year.map(|year| year.to_string())/></label>
                <label>"Abstract" <textarea rows="5" node_ref=abstract_text>{initial.abstract_text.clone()}</textarea></label>
                <div class="library-actions">
                    <button type="submit">"Save metadata"</button>
                    <button type="button" on:click=move |_| on_cancel.run(())>"Cancel"</button>
                </div>
            </fieldset>
            <div class="library-notice" aria-live="polite">{move || form_error.get()}</div>
        </form>
    }
}

#[derive(Clone, Copy)]
enum UploadTarget {
    Topic(TopicId),
    Paper(PaperId),
}

impl UploadTarget {
    fn input_id(self) -> String {
        match self {
            Self::Topic(id) => format!("library-topic-{id}-pdf"),
            Self::Paper(id) => format!("library-paper-{id}-pdf"),
        }
    }
}

#[component]
fn PdfUpload(
    target: UploadTarget,
    refresh: Callback<()>,
    enabled: Signal<bool>,
    pending: RwSignal<bool>,
    #[prop(default = Signal::derive(|| false))] blocked: Signal<bool>,
    #[prop(optional)] reuse: Option<TopicReuse>,
    #[prop(optional)] upload_field: NodeRef<html::Input>,
) -> impl IntoView {
    let bulk = matches!(target, UploadTarget::Topic(_));
    let results = RwSignal::new(Vec::<(String, UploadResult)>::new());
    let input_id = target.input_id();
    let label_for = input_id.clone();

    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let _ = refresh;

    view! {
        <div class="library-upload">
            <Show when=move || enabled.get()>
                <div class:library-drop=bulk
                    on:dragover=move |event| { if bulk { event.prevent_default(); } }
                    on:drop=move |event| {
                        if bulk {
                            event.prevent_default();
                            #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
                            if let Some(files) = event.data_transfer().and_then(|data| data.files()) {
                                browser::start_upload(target, files, pending, results, refresh);
                            }
                        }
                    }>
                    {bulk.then(|| view! { <span class="document-mark" aria-hidden="true"></span> })}
                    <label for=label_for.clone()>
                        {if bulk { "Drop PDF files here or choose files" } else { "Attach PDF" }}
                    </label>
                    <input id=input_id.clone() type="file" accept="application/pdf" multiple=bulk node_ref=upload_field
                        disabled=move || pending.get() || blocked.get()
                        on:change=move |_event| {
                            #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
                            {
                                use wasm_bindgen::JsCast;
                                if blocked.get_untracked() {
                                    return;
                                }
                                let Some(input) = _event.target().and_then(|node| node.dyn_into::<web_sys::HtmlInputElement>().ok()) else {
                                    return;
                                };
                                if let Some(files) = input.files() {
                                    browser::start_upload(target, files, pending, results, refresh);
                                }
                                input.set_value("");
                            }
                        }/>
                </div>
            </Show>
            <div class="library-notice" aria-live="polite">
                {move || if pending.get() {
                    Some(view! { <p>"Uploading…"</p> }.into_any())
                } else {
                    results.with(|files| (!files.is_empty()).then(|| view! {
                        <ul class="library-upload-results">
                            {files.iter().map(|(name, result)| view! {
                                <li><strong>{name.clone()}</strong> " " {upload_feedback(result, reuse)}</li>
                            }).collect_view()}
                        </ul>
                    }.into_any()))
                }}
            </div>
        </div>
    }
}

fn upload_feedback(result: &UploadResult, reuse: Option<TopicReuse>) -> AnyView {
    match result {
        UploadResult::Accepted { paper_id } => view! {
            "Accepted. " <a href=paper_href(*paper_id)>"Open paper"</a>
        }
        .into_any(),
        UploadResult::Duplicate { existing } => duplicate_paper(*existing, reuse).into_any(),
        UploadResult::Rejected { reason } => view! {
            "Rejected. " {reason.clone()}
        }
        .into_any(),
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use std::time::Duration;

    use domain::dto::PaperStatusEvent;
    use futures::{StreamExt, channel::oneshot, stream::BoxStream};
    use leptos::task::{spawn_local_scoped, spawn_local_scoped_with_cancellation};
    use wasm_bindgen::JsCast;
    use web_sys::{File, FileList, FormData, RequestInit, Response};

    use super::*;
    use crate::api::library::paper_status_stream;

    /// Tracks live ingestion and refreshes processing papers until they finish.
    pub(super) fn watch_status(
        topic_id: TopicId,
        papers: RwSignal<Papers>,
        refresh: Callback<()>,
        revision: RwSignal<u64>,
        refreshing: Memo<bool>,
    ) {
        Effect::new(move |_| {
            let interval = set_interval_with_handle(
                move || {
                    if !refreshing.get_untracked()
                        && papers.with_untracked(|papers| {
                            papers
                                .values()
                                .any(|paper| paper.status == PaperStatus::Processing)
                        })
                    {
                        refresh.try_run(());
                    }
                },
                Duration::from_secs(5),
            );
            if let Ok(interval) = interval {
                on_cleanup(move || interval.clear());
            }
            spawn_local_scoped_with_cancellation(async move {
                const INITIAL_DELAY: Duration = Duration::from_secs(1);
                const MAX_DELAY: Duration = Duration::from_secs(30);
                let mut delay = INITIAL_DELAY;
                loop {
                    if let Ok(stream) = paper_status_stream(topic_id).await {
                        let mut events: BoxStream<'static, Result<PaperStatusEvent, AppError>> =
                            stream.into();
                        refresh.try_run(());
                        while let Some(Ok(event)) = events.next().await {
                            delay = INITIAL_DELAY;
                            let known = papers.try_update(|papers| {
                                let Some(paper) = papers.get_mut(&event.paper_id) else {
                                    return false;
                                };
                                let paper = Arc::make_mut(paper);
                                paper.status = event.status;
                                paper.stage = Some(event.stage);
                                paper.failure_reason = event.failure_reason;
                                true
                            });
                            if known != Some(true) || event.status != PaperStatus::Processing {
                                // The event carries no bibliographic metadata or topic membership.
                                refresh.try_run(());
                            } else {
                                revision.try_update(|value| *value = value.wrapping_add(1));
                            }
                        }
                    }
                    let (wake, wait) = oneshot::channel();
                    if set_timeout_with_handle(
                        move || {
                            let _ = wake.send(());
                        },
                        delay,
                    )
                    .is_err()
                    {
                        break;
                    }
                    if wait.await.is_err() {
                        break;
                    }
                    delay = (delay * 2).min(MAX_DELAY);
                }
            });
        });
    }

    /// Posts the current selection and reports the outcome for each file in order.
    pub(super) fn start_upload(
        target: UploadTarget,
        list: FileList,
        pending: RwSignal<bool>,
        results: RwSignal<Vec<(String, UploadResult)>>,
        refresh: Callback<()>,
    ) {
        if pending.get_untracked() {
            return;
        }
        let files: Vec<_> = (0..list.length())
            .filter_map(|index| list.item(index))
            .collect();
        if files.is_empty() {
            return;
        }
        pending.set(true);
        // Status changes can hide the file input before the upload response arrives.
        spawn_local_scoped(async move {
            let outcomes = match post_files(target, &files).await {
                Ok(outcomes) if outcomes.len() == files.len() => outcomes,
                Ok(_) => rejections(
                    files.len(),
                    "The server returned incomplete upload results.",
                ),
                Err(reason) => rejections(files.len(), reason),
            };
            results.try_set(files.iter().map(File::name).zip(outcomes).collect());
            pending.try_set(false);
            refresh.try_run(());
        });
    }

    fn rejections(count: usize, reason: &str) -> Vec<UploadResult> {
        vec![
            UploadResult::Rejected {
                reason: reason.to_owned()
            };
            count
        ]
    }

    async fn post_files(
        target: UploadTarget,
        files: &[File],
    ) -> Result<Vec<UploadResult>, &'static str> {
        const FORM_ERROR: &str = "Could not prepare this upload.";
        const REQUEST_ERROR: &str = "Could not reach the server. Try uploading again.";
        const RESPONSE_ERROR: &str = "Could not read the server's upload result.";

        let form = FormData::new().map_err(|_| FORM_ERROR)?;
        let path = match target {
            UploadTarget::Topic(topic_id) => {
                form.append_with_str("topic_id", &topic_id.to_string())
                    .map_err(|_| FORM_ERROR)?;
                "/api/upload".to_owned()
            }
            UploadTarget::Paper(id) => format!("/api/papers/{id}/pdf"),
        };
        for file in files {
            form.append_with_blob_and_filename("file", file, &file.name())
                .map_err(|_| FORM_ERROR)?;
        }
        let options = RequestInit::new();
        options.set_method("POST");
        options.set_body_opt_form_data(Some(&form));
        let window = web_sys::window().ok_or(REQUEST_ERROR)?;
        let response: Response = window
            .fetch_with_str_and_init(&path, &options)
            .await
            .map_err(|_| REQUEST_ERROR)?
            .dyn_into()
            .map_err(|_| RESPONSE_ERROR)?;
        if !response.ok() {
            return Err(match response.status() {
                400 => "The server could not read the upload. Try choosing the PDF again.",
                404 => "The topic or paper was not found.",
                409 => "You can only attach a PDF to a metadata-only paper.",
                413 => "The upload exceeds the request size limit. Try fewer or smaller files.",
                _ => "Could not upload the PDF. Try again.",
            });
        }
        let body = response
            .text()
            .map_err(|_| RESPONSE_ERROR)?
            .await
            .map_err(|_| RESPONSE_ERROR)?
            .as_string()
            .ok_or(RESPONSE_ERROR)?;
        match target {
            UploadTarget::Topic(_) => serde_json::from_str(&body).map_err(|_| RESPONSE_ERROR),
            UploadTarget::Paper(_) => serde_json::from_str(&body)
                .map(|result| vec![result])
                .map_err(|_| RESPONSE_ERROR),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(id: i64, status: PaperStatus) -> PaperSummary {
        PaperSummary {
            id: PaperId::new(id),
            title: "A Graph of Papers <draft>".into(),
            authors: vec!["Ada Lovelace".into(), "Grace Hopper".into()],
            year: Some(2024),
            abstract_text: Some("Original abstract".into()),
            status,
            stage: (status == PaperStatus::Processing).then_some(JobStage::Extract),
            failure_reason: (status == PaperStatus::Failed)
                .then(|| "The PDF is password protected.".into()),
        }
    }

    #[test]
    fn filter_matches_titles_and_authors_with_optional_status() {
        let paper = summary(1, PaperStatus::Ready);
        assert!(matches_filter(&paper, None, "graph"));
        assert!(matches_filter(&paper, Some(PaperStatus::Ready), "hopper"));
        assert!(!matches_filter(&paper, Some(PaperStatus::Failed), "hopper"));
        assert!(!matches_filter(&paper, None, "original abstract"));
    }

    #[test]
    fn metadata_patch_only_sends_changes_to_preserve_automatic_updates() -> Result<(), AppError> {
        let paper = summary(1, PaperStatus::Ready);
        let unchanged = MetadataPatch::from_form(
            &paper,
            paper.title.clone(),
            " Ada Lovelace \r\n\r\nGrace Hopper",
            "2024",
            "Original abstract".into(),
        )?;
        assert_eq!(unchanged, MetadataPatch::default());
        let changed =
            MetadataPatch::from_form(&paper, "Corrected title".into(), "", "2025", "".into())?;
        assert_eq!(
            changed,
            MetadataPatch {
                title: Some("Corrected title".into()),
                authors: Some(Vec::new()),
                year: Some(2025),
                abstract_text: Some(String::new()),
            }
        );
        assert!(
            MetadataPatch::from_form(&paper, paper.title.clone(), "", "not a year", "".into())
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn browser_normalization_does_not_mark_metadata_as_edited() -> Result<(), AppError> {
        let mut paper = summary(1, PaperStatus::Ready);
        paper.title = "A Graph\r\n of Papers".into();
        paper.authors = vec![" Ada Lovelace ".into(), "Grace Hopper".into()];
        paper.abstract_text = Some("First paragraph.\r\n\rSecond paragraph.\r\n".into());
        let patch = MetadataPatch::from_form(
            &paper,
            "A Graph of Papers".into(),
            " Ada Lovelace \nGrace Hopper",
            "2025",
            "First paragraph.\n\nSecond paragraph.\n".into(),
        )?;
        assert_eq!(
            patch,
            MetadataPatch {
                year: Some(2025),
                ..Default::default()
            }
        );
        Ok(())
    }

    #[cfg(feature = "ssr")]
    fn render(papers: Vec<PaperSummary>) -> String {
        Owner::new().with(|| {
            view! {
                <LibraryContent sources=TopicSources::new(TopicId::new(1), Ok(papers))/>
            }
            .to_html()
        })
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn empty_library_renders_upload_import_and_filters() {
        let page = render(Vec::new());
        for text in [
            "This topic has no papers yet.",
            "Drop PDF files here or choose files",
            "accept=\"application/pdf\"",
            "multiple",
            "Import DOI or arXiv ID",
            "Filter by title or author",
            "Filter by status",
        ] {
            assert!(page.contains(text), "{text}: {page}");
        }
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn library_renders_each_status_with_its_available_actions() {
        let page = render(vec![
            summary(1, PaperStatus::Processing),
            summary(2, PaperStatus::Ready),
            summary(3, PaperStatus::MetadataOnly),
            summary(4, PaperStatus::Failed),
            summary(5, PaperStatus::MetadataOnly),
        ]);
        for text in [
            "href=\"/papers/1\"",
            "A Graph of Papers &lt;draft",
            "Ada Lovelace, Grace Hopper",
            "<span class=\"library-byline-year\">2024</span>",
            "data-status=\"processing\"",
            "Extracting text",
            "data-status=\"ready\"",
            "data-status=\"metadata_only\"",
            "data-status=\"failed\"",
            "The PDF is password protected.",
            "Remove from topic",
            "Delete from library",
            "Edit metadata",
            "aria-live=\"polite\"",
        ] {
            assert!(page.contains(text), "{text}: {page}");
        }
        assert_eq!(page.matches(">Retry</button>").count(), 1);
        assert_eq!(page.matches(">Reprocess</button>").count(), 1);
        assert_eq!(page.matches(">Attach PDF</label>").count(), 2);
        for id in [3, 5] {
            let input = format!("id=\"library-paper-{id}-pdf\"");
            assert!(page.split("<details").any(|section| {
                section.split_once("</details>").is_some_and(|(menu, _)| {
                    menu.contains("name=\"library-paper-actions\"") && menu.contains(&input)
                })
            }));
        }
        assert!(!page.contains("Confirm deletion"));
        assert!(!page.contains("A Graph of Papers <draft>"));
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn duplicate_feedback_distinguishes_topic_upload_from_attachment() {
        Owner::new().with(|| {
            let existing = PaperId::new(8);
            let result = UploadResult::Duplicate { existing };
            let reuse = TopicReuse {
                topic_id: TopicId::new(1),
                papers: RwSignal::new(Papers::new()),
                refresh: Callback::new(|()| ()),
            };
            let bulk = upload_feedback(&result, Some(reuse)).to_html();
            let imported =
                import_feedback(Ok(ImportResult::Duplicate { existing }), reuse).to_html();
            let attachment = upload_feedback(&result, None).to_html();
            for html in [&bulk, &imported, &attachment] {
                assert!(html.contains("Duplicate."));
                assert!(html.contains("href=\"/papers/8\""));
            }
            assert!(bulk.contains("Reuse in this topic"));
            assert!(imported.contains("Reuse in this topic"));
            assert!(!attachment.contains("Reuse in this topic"));

            reuse
                .papers
                .set(index_papers(vec![summary(8, PaperStatus::Ready)]));
            let same_topic = upload_feedback(&result, Some(reuse)).to_html();
            assert!(same_topic.contains("Already in this topic."));
            assert!(!same_topic.contains("Reuse in this topic"));
        });
    }
}
