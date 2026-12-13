//! A conversation keeps its paper selection for the life of the thread.
use super::use_route_id;
use crate::{
    api::{
        ask::{ask, delete_conversation, get_conversation, list_conversations, read_stream},
        library::{PaperFilter, list_papers},
        notes::save_note,
    },
    components::{banner::PaidStatus, citation::CitedText},
};
use domain::{
    chat::{ConversationView, MessageView},
    dto::AnswerEvent,
    enums::{AnswerFlag, MessageRole, NoteKind, Outcome, PaperStatus},
    ids::{ConversationId, PaperId, TopicId},
};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

#[component]
pub(crate) fn AskPage() -> impl IntoView {
    let route = use_route_id();
    view! {
        <h2>"Ask"</h2>
        <For each=move ||route.get() key=|id|*id let:id>
            <TopicAsk topic=TopicId::new(id)/>
        </For>
    }
}

#[derive(Clone, Copy)]
enum Command {
    Open(ConversationId),
    Delete(ConversationId),
    Send,
}

#[component]
fn TopicAsk(topic: TopicId) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if use_context::<crate::server::AppState>().is_none() {
        return ().into_any();
    }
    let initial = use_query_map()
        .with_untracked(|p| p.get_str("paper")?.parse::<i64>().ok())
        .map(PaperId::new);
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
    let history = Resource::new_blocking(|| (), move |()| list_conversations(topic));
    let thread = RwSignal::new(None::<ConversationView>);
    let scope = RwSignal::new(initial.into_iter().collect::<Vec<_>>());
    let question = RwSignal::new(String::new());
    let preview = RwSignal::new(String::new());
    let progress = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());
    let confirm = RwSignal::new(false);
    let active = Memo::new(move |_| thread.with(|t| t.as_ref().map(|c| c.summary.id)));
    let reset = move || {
        thread.set(None);
        scope.set(vec![]);
        question.set(String::new());
        error.set(String::new());
        confirm.set(false);
    };
    let action = Action::new(move |command: &Command| {
        let cmd = *command;
        async move {
            confirm.set(false);
            error.set(String::new());
            let result = async {
                let id = match cmd {
                    Command::Delete(id) => {
                        delete_conversation(id).await.map_err(|e| e.to_string())?;
                        reset();
                        return Ok::<_, String>(());
                    }
                    Command::Open(id) => id,
                    Command::Send => {
                        progress.set("Finding passages…".into());
                        let id = active.get_untracked();
                        let selection = id.is_none().then(|| scope.get_untracked());
                        let stream = ask(topic, id, question.get_untracked(), selection)
                            .await
                            .map_err(|e| e.to_string())?;
                        let (id, _) = read_stream(stream, move |event| match event {
                            AnswerEvent::Sources { sources } => {
                                progress.set(format!("Checking {} passages…", sources.len()))
                            }
                            AnswerEvent::Delta { text } => preview.update(|s| s.push_str(&text)),
                            _ => {}
                        })
                        .await?;
                        id
                    }
                };
                let saved = get_conversation(id).await.map_err(|e| e.to_string())?;
                scope.set(saved.scope_paper_ids.clone());
                thread.set(Some(saved));
                question.set(String::new());
                Ok(())
            }
            .await;
            if let Err(message) = result {
                error.set(message)
            }
            preview.set(String::new());
            progress.set(String::new());
            if !matches!(cmd, Command::Open(_)) {
                history.refetch();
            }
        }
    });
    let busy = action.pending();
    view!{
        <PaidStatus version=action.version()/>
        <div class="ask-grid">
            <aside aria-label="Conversations">
                <button disabled=move ||busy.get() on:click=move |_|reset()>"New conversation"</button>
                <h3>"History"</h3>
                <Suspense>{move ||history.get().map(|result|match result{
                    Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                    Ok(items) if items.is_empty()=>view!{<p>"No conversations yet."</p>}.into_any(),
                    Ok(items)=>items.into_iter().map(|item|{
                        let id=item.id;
                        view!{<button disabled=move ||busy.get() aria-pressed=move ||(active.get()==Some(id)).to_string()
                            on:click=move |_|{action.dispatch(Command::Open(id));}>{item.title}</button>}
                    }).collect_view().into_any()
                })}</Suspense>
            </aside>
            <section>
                <fieldset disabled=move ||busy.get() ||active.get().is_some()>
                    <legend>"Sources"</legend>
                    <p>{move ||if active.get().is_some(){"Start a new conversation to change sources."}else{"Leave all boxes unchecked to search every ready paper."}}</p>
                    <Suspense>{move ||papers.get().map(|result|match result{
                        Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                        Ok(items) if items.is_empty()=>view!{<p>"Add a paper to the library to get started."</p>}.into_any(),
                        Ok(items)=>items.into_iter().map(|p|{
                            let id=p.id;
                            view!{<label><input type="checkbox" prop:checked=move ||scope.with(|s|s.contains(&id))
                                on:change=move |ev|scope.update(|s|{s.retain(|p|*p!=id);if event_target_checked(&ev){s.push(id)}})/>{p.title}</label>}
                        }).collect_view().into_any()
                    })}</Suspense>
                </fieldset>
                {move ||thread.get().map(|t|t.messages.into_iter().map(|message|view!{<Turn topic message/>}).collect_view())}
                <div role="status">{move ||progress.get()}</div>
                <div class="answer-preview">{move ||preview.get()}</div>
                <p role="alert">{move ||error.get()}</p>
                <form on:submit=move |ev|{ev.prevent_default();if !busy.get_untracked(){action.dispatch(Command::Send);}}>
                    <label>"Question"<textarea rows=3 maxlength=8000 required disabled=move ||busy.get()
                        prop:value=move ||question.get() on:input=move |ev|question.set(event_target_value(&ev))></textarea></label>
                    <button disabled=move ||busy.get() ||question.with(|q|q.trim().is_empty())>"Ask question"</button>
                    {move ||active.get().map(|id|view!{
                        <button type="button" disabled=move ||busy.get() on:click=move |_|{
                            if confirm.get_untracked(){action.dispatch(Command::Delete(id));}else{confirm.set(true)}
                        }>{move ||if confirm.get(){"Confirm deletion"}else{"Delete conversation"}}</button>
                    })}
                </form>
            </section>
        </div>
    }.into_any()
}

#[component]
fn Turn(topic: TopicId, message: MessageView) -> impl IntoView {
    if message.role == MessageRole::User {
        return view! {<h3>{message.content}</h3>}.into_any();
    }
    let id = message.id;
    let save = Action::new(move |title: &String| {
        let title = title.clone();
        async move { save_note(topic, NoteKind::Answer, title, None, Some(id), None).await }
    });
    let title = message.content.chars().take(72).collect::<String>();
    let text = if message.content.is_empty() {
        "Answer interrupted.".into()
    } else {
        message.content
    };
    view!{
        <article>
            <CitedText text citations=message.citations/>
            {message.flags.into_iter().map(|flag|view!{<p class="answer-warning">{match flag{
                AnswerFlag::InvalidCitationsRemoved=>"Invalid citations were removed.",
                AnswerFlag::HasUncitedParagraphs=>"Some paragraphs have no supporting citation."
            }}</p>}).collect_view()}
            {(message.outcome==Some(Outcome::Answered)).then(||view!{
                <button type="button" disabled=move ||save.pending().get() ||save.value().with(|v|matches!(v,Some(Ok(_))))
                    on:click=move |_|{save.dispatch(title.clone());}>"Save as note"</button>
                <span role="status">{move ||save.value().get().map(|r|match r{Ok(_)=>"Saved in Notes.".into(),Err(e)=>e.to_string()})}</span>
            })}
        </article>
    }.into_any()
}
