//! A conversation keeps its paper selection for the life of the thread.
use std::collections::BTreeMap;

use super::use_route_id;
use crate::{
    api::{
        ask::{ask, delete_conversation, get_conversation, list_conversations, read_stream},
        library::{PaperFilter, list_papers},
        notes::save_note,
    },
    components::{
        banner::{BannerStatus, StatusBanner, paid_status},
        citation::CitedText,
    },
};
use domain::{
    chat::{ConversationSummary, ConversationView, MessageView},
    dto::AnswerEvent,
    enums::{AnswerFlag, MessageRole, NoteKind, Outcome, PaperStatus},
    error::AppError,
    ids::{ConversationId, PaperId, TopicId},
    settings::ASK_MODELS,
};
use leptos::{html, prelude::*};
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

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
    Restore(ConversationId),
    Delete(ConversationId),
    Send,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Drafts {
    selected: Option<ConversationId>,
    new_question: String,
    new_scope: Vec<PaperId>,
    questions: BTreeMap<ConversationId, String>,
}

impl Drafts {
    fn question(&self) -> &str {
        match self.selected {
            Some(id) => self.questions.get(&id).map_or("", String::as_str),
            None => &self.new_question,
        }
    }

    fn set_question(&mut self, text: String) {
        match self.selected {
            Some(id) if text.is_empty() => {
                self.questions.remove(&id);
            }
            Some(id) => {
                self.questions.insert(id, text);
            }
            None => self.new_question = text,
        }
    }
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
    let drafts = RwSignal::new(Drafts {
        new_scope: initial.into_iter().collect(),
        ..Drafts::default()
    });
    let storage_unavailable = RwSignal::new(false);
    let persist = move || {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        storage_unavailable.set(!drafts.with_untracked(|drafts| browser::save(topic, drafts)));
    };
    let model = RwSignal::new(String::new());
    let preview = RwSignal::new(String::new());
    let progress = RwSignal::new(String::new());
    let error = RwSignal::new(String::new());
    let confirm = RwSignal::new(false);
    let conversation = NodeRef::<html::Section>::new();
    let question_field = NodeRef::<html::Textarea>::new();
    let submit_button = NodeRef::<html::Button>::new();
    let switcher = NodeRef::<html::Details>::new();
    let active = Memo::new(move |_| thread.with(|t| t.as_ref().map(|c| c.summary.id)));
    let can_send = Memo::new(move |_| active.get() == drafts.with(|state| state.selected));
    let scope = Signal::derive(move || {
        thread.with(|thread| {
            thread.as_ref().map_or_else(
                || drafts.with(|state| state.new_scope.clone()),
                |saved| saved.scope_paper_ids.clone(),
            )
        })
    });
    let question = Memo::new(move |_| drafts.with(|state| state.question().to_owned()));
    let reset = move || {
        thread.set(None);
        drafts.update(|state| state.selected = None);
        persist();
        error.set(String::new());
        confirm.set(false);
    };
    let action = Action::new(move |command: &Command| {
        let cmd = *command;
        async move {
            confirm.set(false);
            error.set(String::new());
            let previous = active.get_untracked();
            let result = async {
                let id = match cmd {
                    Command::Delete(id) => {
                        delete_conversation(id).await.map_err(|e| e.to_string())?;
                        drafts.update(|state| {
                            state.questions.remove(&id);
                        });
                        reset();
                        return Ok::<_, String>(());
                    }
                    Command::Open(id) | Command::Restore(id) => id,
                    Command::Send => {
                        if !can_send.get_untracked() {
                            return Ok(());
                        }
                        progress.set("Finding passages…".into());
                        let selection = previous.is_none()
                            .then(|| drafts.with_untracked(|state| state.new_scope.clone()));
                        let selected = model.get_untracked();
                        let stream = ask(
                            topic,
                            previous,
                            question.get_untracked(),
                            selection,
                            (!selected.is_empty()).then_some(selected),
                        )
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
                let saved = get_conversation(id).await.map_err(|error| {
                    if matches!(cmd, Command::Restore(_)) {
                        "Couldn’t reopen this conversation. Try again or copy your draft before starting a new conversation.".to_owned()
                    } else {
                        error.to_string()
                    }
                })?;
                if saved.summary.topic_id != topic {
                    return Err("This conversation belongs to another topic. You can copy your draft and choose a conversation in this topic.".to_owned());
                }
                drafts.update(|state| {
                    if matches!(cmd, Command::Send) {
                        state.set_question(String::new());
                        if previous.is_none() {
                            state.new_scope.clear();
                        }
                    }
                    state.selected = Some(id);
                });
                if !matches!(cmd, Command::Restore(_)) {
                    persist();
                }
                thread.set(Some(saved));
                if matches!(cmd, Command::Open(_)) {
                    if let Some(details) = switcher.get_untracked() {
                        details.set_open(false);
                    }
                    if let Some(section) = conversation.get_untracked() {
                        let _ = section.focus();
                    }
                }
                Ok(())
            }
            .await;
            if let Err(message) = result {
                error.set(message)
            }
            preview.set(String::new());
            progress.set(String::new());
            if matches!(cmd, Command::Send | Command::Delete(_)) {
                history.refetch();
            }
        }
    });
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        if let Some(mut saved) = browser::load(topic) {
            if let Some(paper) = initial {
                saved.selected = None;
                saved.new_scope = vec![paper];
            }
            let selected = saved.selected;
            drafts.set(saved);
            if let Some(id) = selected {
                progress.set("Reopening conversation…".into());
                action.dispatch(Command::Restore(id));
            }
        }
    });
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let _ = Command::Restore;
    let busy = action.pending();
    let paid = paid_status(action.version());
    let key_missing = move || {
        paid.with(|status| {
            status
                .as_ref()
                .is_some_and(|status| status.openai_key_configured == Some(false))
        })
    };
    let open = Callback::new(move |id| {
        if !busy.get_untracked() {
            action.dispatch(Command::Open(id));
        }
    });
    let start = Callback::new(move |()| {
        if busy.get_untracked() {
            return;
        }
        reset();
        if let Some(details) = switcher.get_untracked() {
            details.set_open(false);
        }
        if let Some(field) = question_field.get_untracked() {
            let _ = field.focus();
        }
    });
    view!{
        <Suspense>
            {move || paid.get().map(|status| view! {
                <StatusBanner status=BannerStatus { openai_key_configured: None, ..status }/>
            })}
        </Suspense>
        <div class="ask-grid">
            <details class="ask-switcher" node_ref=switcher>
                <summary>
                    <span>"Conversations"</span>
                    {move || thread.with(|thread| thread.as_ref().map(|saved| saved.summary.title.clone()))
                        .map(|title| view! { <span class="ask-switcher-title">{title}</span> })}
                    <span class="disclosure-chevron" aria-hidden="true"></span>
                </summary>
                <ConversationChoices history active busy start open/>
            </details>
            <section class="ask-thread" aria-label="Conversation" node_ref=conversation tabindex="-1">
                <Show when=move || active.get().is_none() && can_send.get() && !busy.get()>
                    <div class="ask-intro">
                        <h3>"Ask about your papers"</h3>
                        <p>"Ask about methods, findings, or disagreements. Open a citation to check the passage."</p>
                    </div>
                </Show>
                {move ||thread.get().map(|t|t.messages.into_iter().map(|message|view!{<Turn topic message/>}).collect_view())}
                <div role="status">{move ||progress.get()}</div>
                <div class="answer-preview" hidden=move || preview.with(String::is_empty)>
                    {move || preview.get()}
                </div>
                <p role="alert">{move ||error.get()}</p>
                <form class="ask-composer" on:submit=move |ev|{
                    ev.prevent_default();
                    if !busy.get_untracked()
                        && can_send.get_untracked()
                        && submit_button.get_untracked().is_some_and(|button| !button.disabled())
                    {
                        action.dispatch(Command::Send);
                    }
                }>
                    <label>"Question"<textarea node_ref=question_field rows=3 maxlength=8000 required disabled=move ||busy.get()
                        placeholder="How do these papers measure uncertainty?"
                        prop:value=move || question.get()
                        on:input=move |ev| {
                            drafts.update(|state| state.set_question(event_target_value(&ev)));
                            persist();
                        }></textarea></label>
                    <Show when=move || storage_unavailable.get()>
                        <p role="status">"This browser couldn’t save your draft. Copy it before leaving or refreshing."</p>
                    </Show>
                    {move || (!busy.get() && !can_send.get()).then(|| {
                        view! {
                            <button type="button" on:click=move |_| {
                                if let Some(id) = drafts.with_untracked(|state| state.selected) {
                                    action.dispatch(Command::Restore(id));
                                }
                            }>"Retry opening conversation"</button>
                        }
                    })}
                    <details class="ask-sources" hidden=move || !can_send.get()>
                        <summary>{move || scope.with(|selection| match selection.len() {
                            0 => "Sources · All ready papers".to_owned(),
                            1 => "Sources · 1 selected paper".to_owned(),
                            count => format!("Sources · {count} selected papers"),
                        })}</summary>
                        <fieldset aria-label="Select source papers" disabled=move ||busy.get() || !can_send.get() || active.get().is_some()>
                            <p>{move ||if active.get().is_some(){"Start a new conversation to change sources."}else{"Leave all boxes unchecked to search every ready paper."}}</p>
                            <Suspense>{move ||papers.get().map(|result|match result{
                                Err(e)=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
                                Ok(items) if items.is_empty()=>view!{<p>"Add a paper to the library to get started."</p>}.into_any(),
                                Ok(items)=>items.into_iter().map(|p|{
                                    let id=p.id;
                                    view!{<label><input type="checkbox" prop:checked=move ||scope.with(|s|s.contains(&id))
                                        on:change=move |ev| {
                                            drafts.update(|state| {
                                                state.new_scope.retain(|paper| *paper != id);
                                                if event_target_checked(&ev) {
                                                    state.new_scope.push(id);
                                                }
                                            });
                                            persist();
                                        }/>{p.title}</label>}
                                }).collect_view().into_any()
                            })}</Suspense>
                        </fieldset>
                    </details>
                    <Suspense>
                        <div class="ask-controls">
                            <label>"Model"
                                <select disabled=move || busy.get() || key_missing()
                                    prop:value=move || model.get()
                                    on:change=move |ev| model.set(event_target_value(&ev))>
                                    <option value="">"Use Settings default"</option>
                                    {ASK_MODELS.into_iter().map(|option| view! {
                                        <option value=option.id>{option.label}</option>
                                    }).collect_view()}
                                </select>
                            </label>
                            <button type="submit" node_ref=submit_button
                                aria-describedby=move || key_missing().then_some("ask-key-required")
                                disabled=move || busy.get() || !can_send.get() || key_missing() || question.with(|q| q.trim().is_empty())>
                                "Ask question"
                            </button>
                        </div>
                        <Show when=key_missing>
                            <div class="ask-unavailable">
                                <p id="ask-key-required" role="status">"Add an OpenAI API key to send questions. You can still edit your draft."</p>
                                <div class="ask-recovery-links">
                                    <a href=format!("/topics/{topic}/search?mode=keyword")>"Search by keyword"</a>
                                    <a href="/settings#openai-setup" target="_self">"OpenAI setup"</a>
                                </div>
                            </div>
                        </Show>
                    </Suspense>
                    {move ||active.get().map(|id|view!{
                        <div class="conversation-actions">
                            <button type="button" disabled=move ||busy.get() on:click=move |_|{
                                if confirm.get_untracked(){action.dispatch(Command::Delete(id));}else{confirm.set(true)}
                            }>{move ||if confirm.get(){"Confirm deletion"}else{"Delete conversation"}}</button>
                            <Show when=move ||confirm.get()>
                                <button type="button" on:click=move |_|confirm.set(false)>"Cancel"</button>
                            </Show>
                        </div>
                    })}
                </form>
            </section>
            <aside class="ask-history" aria-labelledby="ask-history-heading">
                <h3 id="ask-history-heading">"Conversations"</h3>
                <ConversationChoices history active busy start open/>
            </aside>
        </div>
    }.into_any()
}

#[component]
fn ConversationChoices(
    history: Resource<Result<Vec<ConversationSummary>, AppError>>,
    active: Memo<Option<ConversationId>>,
    #[prop(into)] busy: Signal<bool>,
    start: Callback<()>,
    open: Callback<ConversationId>,
) -> impl IntoView {
    view! {
        <div class="ask-history-actions">
            <button type="button" disabled=move || busy.get()
                on:click=move |_| start.run(())>"New conversation"</button>
            <Suspense fallback=|| view! { <p role="status">"Loading conversations…"</p> }>
                {move || history.get().map(|result| match result {
                    Err(error) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
                    Ok(items) if items.is_empty() => view! { <p>"No conversations yet."</p> }.into_any(),
                    Ok(items) => items.into_iter().map(|item| {
                        let id = item.id;
                        view! {
                            <button type="button" disabled=move || busy.get()
                                aria-pressed=move || (active.get() == Some(id)).to_string()
                                on:click=move |_| open.run(id)>
                                {item.title}
                            </button>
                        }
                    }).collect_view().into_any(),
                })}
            </Suspense>
        </div>
    }
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
mod browser {
    use leptos::prelude::window;

    use super::{Drafts, TopicId};

    fn key(topic: TopicId) -> String {
        format!("paper-graph:ask-drafts:{topic}")
    }

    pub(super) fn load(topic: TopicId) -> Option<Drafts> {
        let storage = window().session_storage().ok()??;
        let value = storage.get_item(&key(topic)).ok()??;
        serde_json::from_str(&value).ok()
    }

    pub(super) fn save(topic: TopicId, drafts: &Drafts) -> bool {
        let (Ok(Some(storage)), Ok(value)) =
            (window().session_storage(), serde_json::to_string(drafts))
        else {
            return false;
        };
        storage.set_item(&key(topic), &value).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_ask_state_restores_threads_and_new_conversation_drafts() -> serde_json::Result<()> {
        let first = ConversationId::new(1);
        let second = ConversationId::new(2);
        let mut state = Drafts {
            new_scope: vec![PaperId::new(3)],
            ..Drafts::default()
        };
        state.set_question("Question for a new thread".into());
        state.selected = Some(second);
        state.set_question("What did the baseline measure?".into());
        state.selected = Some(first);
        state.set_question("温度と収量は？ 🌱".into());

        let mut restored: Drafts = serde_json::from_slice(&serde_json::to_vec(&state)?)?;
        assert_eq!(restored, state);
        assert_eq!(restored.question(), "温度と収量は？ 🌱");
        restored.set_question(String::new());
        assert!(!restored.questions.contains_key(&first));
        restored.selected = Some(second);
        assert_eq!(restored.question(), "What did the baseline measure?");
        restored.selected = None;
        assert_eq!(restored.question(), "Question for a new thread");
        assert_eq!(restored.new_scope, vec![PaperId::new(3)]);
        Ok(())
    }
}

#[component]
fn Turn(topic: TopicId, message: MessageView) -> impl IntoView {
    if message.role == MessageRole::User {
        return view! {<p class="ask-question"><strong>"You"</strong>{message.content}</p>}
            .into_any();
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
