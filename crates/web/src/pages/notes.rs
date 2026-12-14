//! Topic analyses, saved findings and researcher-written notes.

use domain::{
    dto::{AnswerEvent, CitationView, ComparisonTable, PaperSummary},
    enums::{AnswerFlag, NoteKind, Outcome, PaperStatus},
    ids::{MessageId, NoteId, PaperId, TopicId},
    notes::{Note, validate_selection},
};
use leptos::{ev, html, prelude::*};
use leptos_router::hooks::use_query_map;

use super::use_route_id;
use crate::{
    api::{
        ask::{get_conversation, read_stream},
        library::{PaperFilter, list_papers},
        notes::{
            compare_papers, delete_note, get_note, list_notes, save_note, summarize_paper,
            topic_overview, update_note,
        },
    },
    components::{
        banner::PaidStatus,
        citation::CitedText,
        comparison_table::ComparisonView,
        icon::{Glyph, Icon},
        markdown::Markdown,
    },
};

/// Saved notes and analysis controls for the active topic.
#[component]
pub(crate) fn NotesPage() -> impl IntoView {
    let route_id = use_route_id();
    view! {
        <section class="notes-page">
            <h2>"Notes"</h2>
            <For each=move || route_id.get() key=|id| *id let:id>
                <TopicNotes topic=TopicId::new(id)/>
            </For>
        </section>
    }
}

#[derive(Clone)]
struct Entry {
    id: Option<NoteId>,
    kind: NoteKind,
    title: String,
    content: String,
    message: Option<MessageId>,
    citations: Vec<CitationView>,
    table: Option<ComparisonTable>,
}

impl From<Note> for Entry {
    fn from(note: Note) -> Self {
        Self {
            id: Some(note.summary.id),
            kind: note.summary.kind,
            title: note.summary.title,
            content: note.content,
            message: note.source_message_id,
            citations: note.citations,
            table: note.comparison,
        }
    }
}

#[derive(Clone)]
enum Command {
    Write,
    Analyze(Option<(PaperId, String)>),
    Compare(Vec<PaperId>, Vec<String>),
    Open(NoteId),
    Save(String, Option<String>),
    Delete(NoteId),
}

type NoteAction = Action<Command, Result<(), String>>;

#[component]
fn TopicNotes(topic: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return view! {<p role="alert">"Notes are unavailable."</p>}.into_any();
    }
    let papers = Resource::new_blocking(
        || (),
        move |()| {
            list_papers(
                topic,
                PaperFilter {
                    status: Some(PaperStatus::Ready),
                    ..Default::default()
                },
            )
        },
    );
    let notes = Resource::new_blocking(|| (), move |()| list_notes(topic));
    let current = RwSignal::new(None::<Entry>);
    let status = RwSignal::new(String::new());
    let action = Action::new(move |command: &Command| {
        let command = command.clone();
        async move {
            status.set(String::new());
            let entry = match command {
                Command::Write => Some(Entry {
                    id: None,
                    kind: NoteKind::Freeform,
                    title: String::new(),
                    content: String::new(),
                    message: None,
                    citations: vec![],
                    table: None,
                }),
                Command::Analyze(paper) => Some(analyze(topic, paper, status).await?),
                Command::Compare(ids, aspects) => {
                    validate_selection(&ids, &aspects).map_err(|e| e.to_string())?;
                    let title = format!("Comparison · {}", aspects.join(", "))
                        .chars()
                        .take(150)
                        .collect();
                    let table = compare_papers(topic, ids, aspects)
                        .await
                        .map_err(|e| e.to_string())?;
                    Some(Entry {
                        id: None,
                        kind: NoteKind::Comparison,
                        title,
                        content: String::new(),
                        message: None,
                        citations: vec![],
                        table: Some(table),
                    })
                }
                Command::Open(id) => Some(get_note(id).await.map_err(|e| e.to_string())?.into()),
                Command::Save(title, body) => {
                    let mut entry = current.get_untracked().ok_or("Choose a note to save.")?;
                    if let Some(id) = entry.id {
                        update_note(id, Some(title.clone()), body.clone())
                            .await
                            .map_err(|e| e.to_string())?;
                    } else {
                        entry.id = Some(
                            save_note(
                                topic,
                                entry.kind,
                                title.clone(),
                                body.clone(),
                                entry.message,
                                entry.table.clone(),
                            )
                            .await
                            .map_err(|e| e.to_string())?,
                        );
                    }
                    entry.title = title.trim().to_owned();
                    if let Some(text) = body {
                        entry.content = text;
                    }
                    notes.refetch();
                    status.set("Note saved.".into());
                    Some(entry)
                }
                Command::Delete(id) => {
                    delete_note(id).await.map_err(|e| e.to_string())?;
                    notes.refetch();
                    status.set("Note deleted.".into());
                    None
                }
            };
            current.set(entry);
            Ok::<_, String>(())
        }
    });
    let pending = action.pending();
    view! {
        <PaidStatus version=action.version()/>
        <div class="notes-layout">
            <aside class="notes-list">
                <h3>"Saved notes"</h3>
                <button type="button" class="icon-button" aria-label="New note" title="New note"
                    disabled=move ||pending.get() on:click=move |_|{action.dispatch(Command::Write);}><Icon glyph=Glyph::Add/></button>
                <Suspense fallback=||view!{<p>"Loading notes…"</p>}>
                    {move || Suspend::new(async move{
                        match notes.await {
                            Ok(rows) if rows.is_empty()=>view!{<p>"No notes saved yet."</p>}.into_any(),
                            Ok(rows)=>view!{
                                <ul>{rows.into_iter().map(|note|{
                                    let id=note.id;
                                    view!{
                                        <li>
                                            <button type="button" disabled=move || pending.get()
                                                aria-current=move ||current.with(|entry| (entry.as_ref().and_then(|e|e.id)==Some(id)).then_some("true"))
                                                on:click=move |_|{action.dispatch(Command::Open(id));}>
                                                <small>{note.kind.as_str()}</small>{note.title}
                                            </button>
                                        </li>
                                    }
                                }).collect_view()}</ul>
                            }.into_any(),
                            Err(error)=>view!{<p role="alert">{error.to_string()}</p>}.into_any(),
                        }
                    })}
                </Suspense>
            </aside>
            <div class="notes-workspace">
                <div aria-live="polite">
                    {move ||if pending.get(){
                        let message=status.get();
                        view!{<p role="status">{if message.is_empty() {"Working…".into()}else{message}}</p>}.into_any()
                    }else if let Some(Err(error))=action.value().get(){
                        view!{<p class="status-banner" role="alert">{error}</p>}.into_any()
                    }else{
                        view!{<p>{status.get()}</p>}.into_any()
                    }}
                </div>
                {move || current.get().map(|entry| view! { <NoteEditor entry action/> }.into_any())}
                <Suspense fallback=||view!{<p>"Loading papers…"</p>}>
                    {move ||Suspend::new(async move{
                        match papers.await {
                            Ok(rows)=>view!{<AnalysisControls papers=rows action/>}.into_any(),
                            Err(error)=>view!{<p role="alert">{error.to_string()}</p>}.into_any(),
                        }
                    })}
                </Suspense>
            </div>
        </div>
    }.into_any()
}

// Display only the validated message. Stream deltas can still contain invented markers.
async fn analyze(
    topic: TopicId,
    paper: Option<(PaperId, String)>,
    status: RwSignal<String>,
) -> Result<Entry, String> {
    let (kind, title, stream) = match paper {
        Some((id, title)) => (
            NoteKind::Summary,
            format!("Summary · {title}").chars().take(150).collect(),
            summarize_paper(topic, id).await,
        ),
        None => (
            NoteKind::Overview,
            "Topic overview".into(),
            topic_overview(topic).await,
        ),
    };
    let (conversation, message) = read_stream(stream.map_err(|e| e.to_string())?, move |event| {
        if let AnswerEvent::Sources { sources } = event {
            status.set(format!("Checking {} passages…", sources.len()));
        }
    })
    .await?;
    let answer = get_conversation(conversation)
        .await
        .map_err(|e| e.to_string())?
        .messages
        .into_iter()
        .find(|m| m.id == message)
        .ok_or("The analysis is no longer available.")?;
    if answer.outcome != Some(Outcome::Answered) {
        return Err(answer.content);
    }
    status.set(
        if answer.flags.contains(&AnswerFlag::InvalidCitationsRemoved) {
            "Unrecognized citations were removed.".into()
        } else {
            String::new()
        },
    );
    Ok(Entry {
        id: None,
        kind,
        title,
        content: answer.content,
        message: Some(message),
        citations: answer.citations,
        table: None,
    })
}

#[component]
fn AnalysisControls(papers: Vec<PaperSummary>, action: NoteAction) -> impl IntoView {
    let query = use_query_map();
    let requested = Memo::new(move |_| {
        query
            .with(|params| params.get_str("paper")?.parse::<i64>().ok())
            .map(PaperId::new)
    });
    let tool = move || {
        query.with(|params| match params.get_str("tool") {
            Some("summary") => Some("summary"),
            Some("compare") => Some("compare"),
            Some("overview") => Some("overview"),
            _ => None,
        })
    };
    let paper = NodeRef::<html::Select>::new();
    let aspects = NodeRef::<html::Input>::new();
    let selected = RwSignal::new(Vec::<PaperId>::new());
    let pending = action.pending();
    let options = papers.iter().map(|item| {
        let id = item.id;
        view! {
            <option value=id.to_string() selected=move || Some(id) == requested.get()>{item.title.clone()}</option>
        }
    }).collect_view();
    let choices = papers
        .iter()
        .map(|item| {
            let id = item.id;
            view! {
                <label>
                    <input type="checkbox" on:change=move |event|selected.update(|ids|{
                        ids.retain(|p|*p!=id);
                        if event_target_checked(&event){ids.push(id);}
                    })/>
                    {item.title.clone()}
                </label>
            }
        })
        .collect_view();
    let can_compare = papers.len() >= 2;
    let empty = papers.is_empty();
    let initial_paper = papers.first().map(|paper| paper.id);
    let available = papers.iter().map(|paper| paper.id).collect::<Vec<_>>();
    let paper_value = move || {
        requested
            .get()
            .filter(|id| available.contains(id))
            .or(initial_paper)
            .map(|id| id.to_string())
    };
    let summarize = move |_| {
        let Some(id) = paper
            .get_untracked()
            .and_then(|field| field.value().parse::<i64>().ok())
        else {
            return;
        };
        if let Some(item) = papers.iter().find(|item| item.id.get() == id) {
            action.dispatch(Command::Analyze(Some((item.id, item.title.clone()))));
        }
    };
    view! {
        <fieldset class="notes-analysis" disabled=move ||pending.get()>
            <legend>"Analyze papers"</legend>
            {empty.then(|| view! { <p>"Add a ready source to start an analysis."</p> })}
            <details id="summarize-paper" open=move || tool()==Some("summary") || (tool().is_none() && requested.get().is_some())>
                <summary><Icon glyph=Glyph::File/>"Summarize paper"<Icon glyph=Glyph::Chevron/></summary>
                <div class="note-actions">
                    <select aria-label="Paper to summarize" node_ref=paper prop:value=paper_value disabled=empty>{options}</select>
                    <button type="button" disabled=empty on:click=summarize>"Summarize paper"</button>
                </div>
            </details>
            <details id="compare-papers" open=move || tool() == Some("compare")>
                <summary><Icon glyph=Glyph::Library/>"Compare papers"<Icon glyph=Glyph::Chevron/></summary>
                {if can_compare{
                    view!{
                        <p>"Select 2 to 8 papers."</p>
                        <div class="comparison-choices">{choices}</div>
                        <label>"Aspects (1 to 8, separated by commas)"
                            <input type="text" node_ref=aspects value="Method, Dataset, Results"/>
                        </label>
                        <button type="button" on:click=move |_|{
                            if let Some(input)=aspects.get_untracked(){
                                let columns=input.value().split(',').map(|s|s.trim().to_owned()).collect();
                                action.dispatch(Command::Compare(selected.get_untracked(),columns));
                            }
                        }>"Generate comparison"</button>
                    }.into_any()
                }else{view!{<p>"Comparisons need at least two ready papers."</p>}.into_any()}}
            </details>
            <details id="topic-overview" open=move || tool()==Some("overview")>
                <summary><Icon glyph=Glyph::Tools/>"Topic overview"<Icon glyph=Glyph::Chevron/></summary>
                <p>"Review themes across the topic’s ready sources."</p>
                <button type="button" disabled=empty on:click=move |_|{action.dispatch(Command::Analyze(None));}>"Generate topic overview"</button>
            </details>
        </fieldset>
    }
}

#[component]
fn NoteEditor(entry: Entry, action: NoteAction) -> impl IntoView {
    let title = NodeRef::<html::Input>::new();
    title.on_load(|input| {
        let _ = input.focus();
    });
    let body = NodeRef::<html::Textarea>::new();
    let confirming = RwSignal::new(false);
    let pending = action.pending();
    let save = move |event: ev::SubmitEvent| {
        event.prevent_default();
        if !pending.get_untracked()
            && let Some(input) = title.get_untracked()
        {
            action.dispatch(Command::Save(
                input.value(),
                body.get_untracked().map(|field| field.value()),
            ));
        }
    };
    let contents = if let Some(table) = entry.table {
        view! {<ComparisonView table/>}.into_any()
    } else if entry.kind == NoteKind::Freeform {
        view!{
            <label>"Note text (Markdown)"
                <textarea required rows="7" node_ref=body prop:value=entry.content.clone()>{entry.content.clone()}</textarea>
            </label>
            {entry.id.map(|_|view!{<details><summary>"Saved preview"</summary><Markdown text=entry.content/></details>})}
        }.into_any()
    } else {
        view! {<CitedText text=entry.content citations=entry.citations/>}.into_any()
    };
    view! {
        <article class="note-editor">
            <h3>{if entry.id.is_some(){"Saved note"}else{"New note"}}</h3>
            <form on:submit=save>
                <label>"Title"<input type="text" required maxlength="250" node_ref=title value=entry.title/></label>
                {contents}
                <div class="note-actions">
                    <button type="submit" disabled=move ||pending.get()>{if entry.id.is_some(){"Save changes"}else{"Save note"}}</button>
                    {entry.id.map(|id|view!{
                        <button type="button" disabled=move ||pending.get() on:click=move |_|{
                            if confirming.get_untracked(){action.dispatch(Command::Delete(id));}else{confirming.set(true);}
                        }>{move ||if confirming.get(){"Confirm deletion"}else{"Delete note"}}</button>
                        <Show when=move ||confirming.get()>
                            <button type="button" on:click=move |_|confirming.set(false)>"Cancel"</button>
                        </Show>
                    })}
                </div>
            </form>
        </article>
    }
}
