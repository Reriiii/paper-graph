//! Grounded conversation, source scope, and browser-tab draft recovery.

use std::collections::BTreeMap;

use super::{
    library::{LibraryContent, ScopeControls, TopicSources},
    workspace::{PanelToggle, Panels, SidePane, Workspace, workspace_layout},
};
use crate::{
    api::{
        ask::{
            ask, chat_index, delete_conversation, get_conversation, list_conversations,
            read_stream, set_conversation_scope,
        },
        graph::graph_comparison_candidates,
        health::{ModelCheck, check_chat_models},
        notes::save_note,
    },
    components::{
        banner::paid_status,
        citation::{CitedText, WorkspaceEvidence},
        icon::{BrandMark, Glyph, Icon},
    },
};
use domain::{
    chat::{ConversationScope, ConversationSummary, ConversationView, MessageView},
    dto::{AnswerEvent, AnswerStage, AnswerStep},
    enums::{AnswerFlag, MessageRole, NoteKind, Outcome},
    error::AppError,
    ids::{ConversationId, MessageId, PaperId, TopicId},
    settings::{ASK_MODELS, ChatEmbedding, ChatReranker, ChatRetrieval, NvidiaModel},
};
use leptos::{html, prelude::*};
use leptos_router::hooks::use_query_map;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
enum Command {
    Open(ConversationId),
    Restore(ConversationId),
    Delete(ConversationId),
    SetSources(SourceChoice),
    Recover,
    Send(Option<ChatRetrieval>),
}

#[derive(Clone, Copy)]
enum SourceChoice {
    AllReady,
    Paper(PaperId, bool),
}

impl SourceChoice {
    fn apply(self, mut selected: Vec<PaperId>) -> Option<Vec<PaperId>> {
        match self {
            Self::AllReady => None,
            Self::Paper(paper, checked) => {
                selected.retain(|id| *id != paper);
                if checked {
                    selected.push(paper);
                }
                Some(selected)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Receipt {
    origin: Option<ConversationId>,
    submitted: String,
    conversation: ConversationId,
    message: MessageId,
}

impl Receipt {
    fn outcome(&self, saved: &ConversationView, topic: TopicId) -> Option<Outcome> {
        if saved.summary.topic_id != topic || saved.summary.id != self.conversation {
            return None;
        }
        saved
            .messages
            .iter()
            .find(|message| message.id == self.message && message.role == MessageRole::Assistant)?
            .outcome
    }
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Drafts {
    selected: Option<ConversationId>,
    model: String,
    new_retrieval: Option<ChatRetrieval>,
    retrieval: BTreeMap<ConversationId, ChatRetrieval>,
    new_question: String,
    new_scope: Vec<PaperId>,
    new_scope_mode: Option<ConversationScope>,
    paper_bookmark: Option<String>,
    graph_pair: Option<GraphLaunch>,
    questions: BTreeMap<ConversationId, String>,
    receipt: Option<Receipt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum GraphLaunch {
    Pair([PaperId; 2]),
    Invalid,
}

impl Drafts {
    fn selected_model(&self) -> &'static str {
        if let Some(model) = NvidiaModel::from_id(&self.model) {
            return model.id();
        }
        ASK_MODELS
            .iter()
            .find(|option| option.id == self.model)
            .map_or("", |option| option.id)
    }

    fn question(&self) -> &str {
        self.question_for(self.selected)
    }

    fn question_for(&self, slot: Option<ConversationId>) -> &str {
        match slot {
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

    fn clear_submitted(&mut self, receipt: &Receipt) {
        if self.question_for(receipt.origin) == receipt.submitted {
            match receipt.origin {
                Some(id) => {
                    self.questions.remove(&id);
                }
                None => self.new_question.clear(),
            }
        }
    }

    fn scope_mode(&self) -> ConversationScope {
        self.new_scope_mode.unwrap_or(if self.new_scope.is_empty() {
            ConversationScope::AllReady
        } else {
            ConversationScope::Fixed
        })
    }

    fn apply_paper_bookmark(&mut self, paper: Option<String>) -> bool {
        if self.paper_bookmark == paper {
            return false;
        }
        self.paper_bookmark = paper;
        let Some(paper) = self.paper_bookmark.as_deref() else {
            return false;
        };
        self.selected = None;
        self.graph_pair = None;
        self.new_scope_mode = Some(ConversationScope::Fixed);
        self.new_scope = paper
            .parse::<i64>()
            .ok()
            .map(PaperId::new)
            .into_iter()
            .collect();
        true
    }

    fn apply_graph_pair(&mut self, papers: &[String]) {
        let pair = match papers {
            [first, second] => first
                .parse::<PaperId>()
                .ok()
                .zip(second.parse::<PaperId>().ok()),
            _ => None,
        };
        self.selected = None;
        self.paper_bookmark = None;
        self.new_scope_mode = Some(ConversationScope::Fixed);
        self.new_scope.clear();
        self.graph_pair = Some(match pair {
            Some((first, second)) if first != second && first.get() > 0 && second.get() > 0 => {
                self.new_scope.extend([first, second]);
                GraphLaunch::Pair([first, second])
            }
            _ => GraphLaunch::Invalid,
        });
    }
}

async fn load_thread(topic: TopicId, id: ConversationId) -> Result<ConversationView, String> {
    let saved = get_conversation(id)
        .await
        .map_err(|error| error.to_string())?;
    if saved.summary.topic_id != topic || saved.summary.id != id {
        return Err("This conversation is unavailable in this topic.".into());
    }
    Ok(saved)
}

// Wait for Leptos to render the new turn before reading the transcript's height.
fn scroll_to_latest(transcript: NodeRef<html::Section>) {
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    if let Some(section) = transcript.try_get_untracked().flatten() {
        request_animation_frame(move || section.set_scroll_top(section.scroll_height()));
    }
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let _ = transcript;
}

#[component]
pub(super) fn TopicChat(topic: TopicId, sources: TopicSources) -> impl IntoView {
    let evidence = WorkspaceEvidence::new();
    provide_context(evidence);
    let pane = RwSignal::new(SidePane::Chat);
    let panels = Panels::new(evidence);
    let workspace = Workspace {
        evidence,
        pane,
        panels,
        sources,
    };
    let query = use_query_map();
    let paper_query = move || query.with(|p| p.get_all("paper").unwrap_or_default());
    let mut initial = Drafts::default();
    let requested = untrack(paper_query);
    if requested.len() > 1 {
        initial.apply_graph_pair(&requested);
    } else {
        initial.apply_paper_bookmark(requested.into_iter().next());
    }

    let ready = sources.ready();
    let history = Resource::new_blocking(|| (), move |()| list_conversations(topic));
    let thread = RwSignal::new(None::<ConversationView>);
    let drafts = RwSignal::new(initial);
    let storage_unavailable = RwSignal::new(false);
    let persist = move || {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        if let Some(saved) = drafts.try_with_untracked(|drafts| browser::save(topic, drafts)) {
            storage_unavailable.try_set(!saved);
        }
    };
    let model = Memo::new(move |_| drafts.with(Drafts::selected_model));
    let preview = RwSignal::new(String::new());
    let progress = RwSignal::new(String::new());
    let steps = RwSignal::new(Vec::<AnswerStep>::new());
    let pending_turn = RwSignal::new(None::<String>);
    let elapsed = RwSignal::new(0_u32);
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        elapsed.set(0);
        if pending_turn.with(Option::is_some)
            && let Ok(timer) = set_interval_with_handle(
                move || elapsed.update(|seconds| *seconds += 1),
                std::time::Duration::from_secs(1),
            )
        {
            on_cleanup(move || timer.clear());
        }
    });
    let error = RwSignal::new(String::new());
    let source_error = RwSignal::new(String::new());
    let saving_sources = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let conversation = NodeRef::<html::Section>::new();
    let question_field = NodeRef::<html::Textarea>::new();
    let switcher = NodeRef::<html::Details>::new();
    let active = Memo::new(move |_| thread.with(|t| t.as_ref().map(|c| c.summary.id)));
    let messages = Memo::new(move |_| {
        thread.with(|thread| {
            thread
                .as_ref()
                .map_or_else(Vec::new, |saved| saved.messages.clone())
        })
    });
    let selected = Memo::new(move |_| drafts.with(|state| state.selected));
    let retrieval = Memo::new(move |_| {
        drafts.with(|state| match state.selected {
            Some(id) => state.retrieval.get(&id).copied(),
            None => state.new_retrieval,
        })
    });
    let set_retrieval = Callback::new(move |choice: Option<ChatRetrieval>| {
        drafts.update(|state| match (state.selected, choice) {
            (None, _) => state.new_retrieval = choice,
            (Some(id), Some(value)) => {
                state.retrieval.insert(id, value);
            }
            (Some(id), None) => {
                state.retrieval.remove(&id);
            }
        });
        persist();
    });
    Effect::new(move |_| {
        messages.track();
        evidence.clear(false);
    });
    let awaiting_read = Memo::new(move |_| drafts.with(|state| state.receipt.is_some()));
    let scope_mode = Memo::new(move |_| {
        thread.with(|thread| match thread {
            Some(saved) => saved.scope_mode,
            None => Some(drafts.with(Drafts::scope_mode)),
        })
    });
    let scope = Memo::new(move |_| {
        ready.with(|ready| match scope_mode.get() {
            Some(ConversationScope::AllReady) => ready.clone(),
            Some(ConversationScope::Fixed) => thread.with(|thread| {
                let eligible = |ids: &[PaperId]| {
                    ids.iter()
                        .copied()
                        .filter(|id| ready.contains(id))
                        .collect()
                };
                match thread {
                    Some(saved) => eligible(&saved.scope_paper_ids),
                    None => drafts.with(|state| eligible(&state.new_scope)),
                }
            }),
            None => Vec::new(),
        })
    });
    let question = Memo::new(move |_| drafts.with(|state| state.question().to_owned()));
    let graph_pair = Memo::new(move |_| {
        drafts.with(|state| {
            state
                .selected
                .is_none()
                .then_some(state.graph_pair)
                .flatten()
        })
    });
    let pair_eligibility = Resource::new(
        move || match graph_pair.get() {
            Some(GraphLaunch::Pair(pair))
                if ready.with(|ids| pair.iter().all(|id| ids.contains(id))) =>
            {
                Some(pair)
            }
            _ => None,
        },
        move |pair| async move {
            let pair = pair?;
            let available = graph_comparison_candidates(topic).await;
            Some((pair, available))
        },
    );
    let pair_unavailable = Memo::new(move |_| match graph_pair.get() {
        Some(GraphLaunch::Pair(pair)) => {
            let missing = ready.with(|ready| pair.into_iter().find(|id| !ready.contains(id)));
            let missing = if let Some(id) = missing {
                Some(id)
            } else {
                match pair_eligibility.get().flatten() {
                    Some((checked, Ok(available))) if checked == pair => pair
                        .into_iter()
                        .find(|id| !available.iter().any(|paper| paper.paper_id == *id)),
                    Some((checked, Err(_))) if checked == pair => return Some(
                        "Couldn’t check the selected papers. Reopen the pair from Graph to retry."
                            .into(),
                    ),
                    _ => return Some("Checking the selected papers…".into()),
                }
            };
            missing.map(|id| {
                let paper = sources.title(id).unwrap_or_else(|| format!("Paper {id}"));
                format!("{paper} is unavailable. Choose ready papers in Sources.")
            })
        }
        Some(GraphLaunch::Invalid) => Some("Choose two distinct topic papers in Sources.".into()),
        None => None,
    });
    let edit = Callback::new(move |text: String| {
        drafts.update(|state| state.set_question(text));
        persist();
    });
    let reset = move || {
        thread.try_set(None);
        drafts.try_update(|state| state.selected = None);
        persist();
        error.try_set(String::new());
        confirm.try_set(false);
    };

    let recover = move |receipt: Receipt| async move {
        progress.try_set("Checking the saved conversation…".into());
        let saved = load_thread(topic, receipt.conversation)
            .await
            .map_err(|error| {
                format!("Couldn’t check the saved conversation. Your draft is still here. {error}")
            })?;
        let Some(outcome) = receipt.outcome(&saved, topic) else {
            if selected.try_get_untracked().flatten() == Some(receipt.conversation) {
                thread.try_set(Some(saved));
            }
            return Err(
                "The saved reply is still incomplete. Check for it again before sending."
                    .to_owned(),
            );
        };
        let answered = matches!(outcome, Outcome::Answered | Outcome::NotFound);
        let show_saved = drafts
            .try_update(|state| {
                if state.receipt.as_ref() != Some(&receipt) {
                    return false;
                }
                state.receipt = None;
                if answered {
                    let clear_new_scope =
                        receipt.origin.is_none() && state.new_question == receipt.submitted;
                    state.clear_submitted(&receipt);
                    if clear_new_scope {
                        if let Some(choice) = state.new_retrieval.take() {
                            state.retrieval.insert(receipt.conversation, choice);
                        }
                        state.new_scope.clear();
                        state.new_scope_mode = None;
                        state.graph_pair = None;
                    }
                    if state.selected == receipt.origin {
                        state.selected = Some(receipt.conversation);
                    }
                }
                state.selected == Some(receipt.conversation)
            })
            .unwrap_or(false);
        if show_saved {
            thread.try_set(Some(saved));
        }
        persist();
        Ok(answered || show_saved)
    };

    let action = Action::new(move |command: &Command| {
        let command = *command;
        async move {
            if let Command::SetSources(choice) = command {
                source_error.try_set(String::new());
                let current = thread.with_untracked(|thread| {
                    thread
                        .as_ref()
                        .map(|saved| (saved.summary.id, saved.scope_paper_ids.clone()))
                });
                if let Some((id, selected_ids)) = current {
                    let selection = choice.apply(selected_ids);
                    saving_sources.try_set(true);
                    let result = set_conversation_scope(topic, id, selection.clone()).await;
                    saving_sources.try_set(false);
                    match result {
                        Ok(()) => {
                            thread.try_update(|thread| {
                                if let Some(saved) =
                                    thread.as_mut().filter(|saved| saved.summary.id == id)
                                {
                                    saved.scope_mode = Some(if selection.is_some() {
                                        ConversationScope::Fixed
                                    } else {
                                        ConversationScope::AllReady
                                    });
                                    saved.scope_paper_ids = selection.unwrap_or_default();
                                }
                            });
                        }
                        Err(error) => {
                            source_error.try_set(format!("Couldn’t update sources. {error}"));
                        }
                    }
                }
                return;
            }
            source_error.try_set(String::new());
            confirm.try_set(false);
            error.try_set(String::new());
            let result = async {
                match command {
                    Command::Delete(id) => {
                        delete_conversation(id).await.map_err(|error| error.to_string())?;
                        drafts.try_update(|state| {
                            state.questions.remove(&id);
                            state.retrieval.remove(&id);
                            if state.receipt.as_ref().is_some_and(|receipt| receipt.conversation == id) {
                                state.receipt = None;
                            }
                        });
                        reset();
                    }
                    Command::Open(id) | Command::Restore(id) => {
                        progress.try_set("Opening conversation…".into());
                        let saved = load_thread(topic, id).await?;
                        drafts.try_update(|state| state.selected = Some(id));
                        thread.try_set(Some(saved));
                        persist();
                        if matches!(command, Command::Open(_)) {
                            if let Some(details) = switcher.get_untracked() {
                                details.set_open(false);
                            }
                            if let Some(section) = conversation.get_untracked() {
                                let _ = section.focus();
                            }
                        }
                    }
                    Command::Recover => {
                        if let Some(receipt) = drafts.with_untracked(|state| state.receipt.clone())
                            && !recover(receipt).await? {
                            return Err("The saved reply did not complete. Your draft is available to edit and send again.".into());
                        }
                    }
                    Command::SetSources(_) => {}
                    Command::Send(retrieval) => {
                        let origin = active.get_untracked();
                        let text = question.get_untracked();
                        let ids = scope.get_untracked();
                        if origin != selected.get_untracked() || text.trim().is_empty() || ids.is_empty() || awaiting_read.get_untracked() || pair_unavailable.with_untracked(Option::is_some) {
                            return Ok(());
                        }
                        let selection = (origin.is_none() && scope_mode.get_untracked() == Some(ConversationScope::Fixed)).then_some(ids);
                        let pair = match graph_pair.get_untracked() {
                            Some(GraphLaunch::Pair(pair)) => Some(pair),
                            _ => None,
                        };
                        let model = model.get_untracked();
                        steps.set(vec![AnswerStep {stage: AnswerStage::Searching, elapsed_ms: 0}]);
                        pending_turn.set(Some(text.clone()));
                        progress.set("Finding passages…".into());
                        scroll_to_latest(conversation);
                        let streamed = match ask(topic, origin, text.clone(), selection, (!model.is_empty()).then(|| model.to_owned()), pair, retrieval).await {
                            Ok(stream) => read_stream(stream, move |event| match event {
                                AnswerEvent::Started { conversation_id, message_id } => {
                                    drafts.try_update(|state| state.receipt = Some(Receipt {
                                        origin, submitted: text.clone(), conversation: conversation_id, message: message_id,
                                    }));
                                    persist();
                                }
                                AnswerEvent::Progress { step } => {
                                    progress.try_set(format!("{}…", stage_label(step.stage)));
                                    steps.try_update(|log| log.push(step));
                                }
                                AnswerEvent::Sources { sources } => {
                                    progress.try_set(format!("Checking {} passages…", sources.len()));
                                    if !sources.is_empty() {
                                        let elapsed_ms = u64::from(elapsed.get_untracked()) * 1000;
                                        steps.try_update(|log| log.push(AnswerStep {stage: AnswerStage::Reading, elapsed_ms}));
                                    }
                                }
                                AnswerEvent::Delta { text } => { preview.try_update(|value| value.push_str(&text)); }
                                _ => {}
                            }).await.map(|_| ()),
                            Err(error) => Err(error.to_string()),
                        };
                        let receipt = drafts.try_with_untracked(|state| state.receipt.clone()).flatten();
                        if let Some(receipt) = receipt && recover(receipt).await? {
                            return Ok(());
                        }
                        streamed?;
                    }
                }
                Ok::<_, String>(())
            }.await;
            if let Err(message) = result {
                error.try_set(message);
            }
            pending_turn.try_set(None);
            preview.try_set(String::new());
            progress.try_set(String::new());
            if matches!(command, Command::Send(_) | Command::Recover) {
                scroll_to_latest(conversation);
            }
            if !drafts.is_disposed()
                && matches!(
                    command,
                    Command::Send(_) | Command::Delete(_) | Command::Recover
                )
            {
                history.refetch();
            }
        }
    });

    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    {
        let navigate = leptos_router::hooks::use_navigate();
        Effect::new(move |previous: Option<bool>| {
            let paper = paper_query();
            if previous.is_none()
                && let Some(saved) = browser::load(topic)
            {
                drafts.set(saved);
            }
            let mut consumed = previous.unwrap_or_default() && paper.len() > 1;
            if paper.len() > 1 && !consumed && !awaiting_read.get() {
                consumed = true;
                drafts.update(|state| state.apply_graph_pair(&paper));
                thread.set(None);
                persist();
                if !storage_unavailable.get_untracked() {
                    navigate(
                        &format!("/topics/{topic}/ask"),
                        leptos_router::NavigateOptions {
                            replace: true,
                            scroll: false,
                            ..Default::default()
                        },
                    );
                }
            } else if paper.len() <= 1
                && drafts.try_update(|state| state.apply_paper_bookmark(paper.into_iter().next()))
                    == Some(true)
            {
                thread.set(None);
            }
            persist();
            if previous.is_none() {
                let (recover, selected) =
                    drafts.with_untracked(|state| (state.receipt.is_some(), state.selected));
                if recover {
                    action.dispatch(Command::Recover);
                } else if let Some(id) = selected {
                    action.dispatch(Command::Restore(id));
                }
            }
            consumed
        });
    }
    #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
    let _ = Command::Restore;

    let paid = paid_status(action.version());
    let custom = move || {
        paid.get()
            .and_then(|s| s.chat_retrieval)
            .and(retrieval.get())
    };
    let index_target = Memo::new(move |_| {
        let choice = retrieval.get()?;
        let default = paid.get()?.chat_retrieval?;
        (default.embedding != choice.embedding && !scope.with(Vec::is_empty))
            .then(|| (choice.embedding, scope.get()))
    });
    let prepare = Action::new(move |target: &(ChatEmbedding, Vec<PaperId>)| {
        let (embedding, ids) = target.clone();
        async move { chat_index(topic, ids, embedding, true).await }
    });
    Effect::new(move |_| {
        index_target.track();
        prepare.value().set(None);
    });
    let checks = Action::new(|_: &()| check_chat_models());
    let busy = Signal::derive(move || {
        action.pending().get() || prepare.pending().get() || checks.pending().get()
    });
    let missing = Resource::new(
        move || (index_target.get(), prepare.version().get()),
        move |(target, _)| async move {
            let Some((embedding, ids)) = target else {
                return Ok(0);
            };
            chat_index(topic, ids, embedding, false).await
        },
    );
    let needs_index = move || index_target.get().is_some() && !matches!(missing.get(), Some(Ok(0)));
    let blocked = move || {
        paid.with(|status| {
            status.as_ref().and_then(|status| {
                if status.local_model.is_some() {
                    None
                } else if status.nvidia_key_configured == Some(false) {
                    Some("Add NVIDIA_API_KEY to send messages. You can still edit your draft.")
                } else if status.openai_key_configured == Some(false) {
                    Some("Add an OpenAI API key to send messages. You can still edit your draft.")
                } else if status.budget_remaining_usd.is_some_and(|usd| usd <= 0.0)
                    && status.budget_limit_usd > 0.0
                {
                    Some("The monthly spending limit is reached. Your draft is still available.")
                } else {
                    None
                }
            })
        })
    };
    let can_send = move || {
        !busy.get()
            && !needs_index()
            && active.get() == selected.get()
            && !awaiting_read.get()
            && !scope.with(Vec::is_empty)
            && pair_unavailable.with(Option::is_none)
            && blocked().is_none()
            && question.with(|text| !text.trim().is_empty())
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
    let sources_locked =
        Signal::derive(move || busy.get() || active.get() != selected.get() || awaiting_read.get());
    let choose_sources = move |choice| {
        if sources_locked.get_untracked() {
            return;
        }
        if active.get_untracked().is_some() {
            action.dispatch(Command::SetSources(choice));
        } else {
            drafts.update(|state| {
                let scope = choice.apply(std::mem::take(&mut state.new_scope));
                state.new_scope_mode = Some(if scope.is_some() {
                    ConversationScope::Fixed
                } else {
                    ConversationScope::AllReady
                });
                state.new_scope = scope.unwrap_or_default();
                state.graph_pair = None;
            });
            persist();
        }
    };
    let scope_controls = ScopeControls {
        cited: Signal::derive(move || {
            evidence
                .selected
                .with(|item| item.as_ref().and_then(|c| c.paper_id))
        }),
        selected: Signal::derive(move || {
            if scope_mode.get() == Some(ConversationScope::AllReady) {
                Vec::new()
            } else {
                scope.get()
            }
        }),
        all_ready: Signal::derive(move || scope_mode.get() == Some(ConversationScope::AllReady)),
        locked: sources_locked,
        saving: saving_sources.into(),
        error: source_error.into(),
        select: Callback::new(move |(id, checked)| {
            if ready.with_untracked(|ready| ready.contains(&id)) {
                choose_sources(SourceChoice::Paper(id, checked));
            }
        }),
        select_all: Callback::new(move |()| choose_sources(SourceChoice::AllReady)),
    };
    let sources_view = view! { <LibraryContent sources scope=Some(scope_controls)/> };
    let chat = view! {
        <div class="chat-header">
            <PanelToggle panel=panels.sources evidence/>
            <h2 id="workspace-chat-title">"Chat"</h2>
            <div class="chat-toolbar">
            <button type="button" class="icon-button" aria-label="New conversation" title="New conversation"
                disabled=move || busy.get() on:click=move |_| start.run(())><Icon glyph=Glyph::Edit/></button>
            <details class="ask-switcher" node_ref=switcher>
                <summary class="icon-button" aria-label="Conversation history" title="Conversation history">
                    <Icon glyph=Glyph::History/>
                </summary>
                <div class="history-menu">
                <ConversationChoices history active busy open/>
            {move || active.get().map(|id| view! {
                <div class="conversation-actions" role="group" aria-label="Active conversation">
                    <button type="button" class:icon-button=move || !confirm.get()
                        disabled=move || busy.get() aria-label="Delete conversation" title="Delete conversation"
                        on:click=move |_| {
                            if confirm.get_untracked() { action.dispatch(Command::Delete(id)); } else { confirm.set(true); }
                        }>
                        <Show when=move || confirm.get() fallback=|| view! { <Icon glyph=Glyph::Trash/> }>
                            "Delete conversation"
                        </Show>
                    </button>
                    <Show when=move || confirm.get()>
                        <button type="button" class="icon-button" aria-label="Cancel deletion" title="Cancel deletion"
                            on:click=move |_| confirm.set(false)><Icon glyph=Glyph::Close/></button>
                    </Show>
                </div>
            })}
                </div>
            </details>
            <PanelToggle panel=panels.tools evidence/>
            </div>
        </div>
        <section class="ask-thread" aria-label="Conversation" node_ref=conversation tabindex="-1">

            <Show when=move || selected.get().is_none() && !action.pending().get() && !awaiting_read.get()>
                <div class="ask-intro">
                    <h3>"Ask your sources"</h3>
                    <div class="chat-starters" hidden=move || !question.with(String::is_empty)>
                        {["What are the main findings?", "How did the authors collect their data?", "Where do these sources disagree?"]
                            .map(|prompt| view! {
                                <button type="button" on:click=move |_| {
                                    edit.run(prompt.to_owned());
                                    if let Some(field) = question_field.get_untracked() {
                                        let _ = field.focus();
                                    }
                                }>{prompt}</button>
                            }).collect_view()}
                    </div>
                </div>
            </Show>
            {move || messages.get().into_iter().map(|message| view! { <Turn topic message/> }).collect_view()}
            {move || pending_turn.get().map(|text| view! { <p class="ask-question"><strong>"You"</strong>{text}</p> })}
            <Show when=move || pending_turn.with(Option::is_some)>
                <details class="answer-activity live" open>
                    <summary>
                        <span role="status">{move || progress.get()}</span>
                        <span class="activity-time" aria-hidden="true">{move || format!("{}s", elapsed.get())}</span>
                    </summary>
                    <ol>{move || activity_rows(steps.get())}</ol>
                </details>
            </Show>
            <p class="chat-progress" role="status" hidden=move || progress.with(String::is_empty) || pending_turn.with(Option::is_some)>
                {move || progress.get()}
            </p>
            <div class="answer-preview" hidden=move || preview.with(String::is_empty)>
                <strong>"Assistant · Draft response"</strong>
                <p>{move || preview.get()}</p>
            </div>
            <p role="alert" hidden=move || error.with(String::is_empty)>{move || error.get()}</p>
            <Show when=move || !busy.get() && awaiting_read.get()>
                <div class="conversation-actions">
                    <button type="button" on:click=move |_| { action.dispatch(Command::Recover); }>"Check for saved reply"</button>
                    <button type="button" on:click=move |_| {
                        drafts.update(|state| state.receipt = None);
                        persist();
                        error.set(String::new());
                    }>"Keep draft and stop checking"</button>
                </div>
            </Show>
            <Show when=move || !busy.get() && active.get() != selected.get()>
                <button type="button" on:click=move |_| {
                    if let Some(id) = selected.get_untracked() { action.dispatch(Command::Restore(id)); }
                }>"Retry opening conversation"</button>
            </Show>
        </section>
        <form class="ask-composer" on:submit=move |event| {
            event.prevent_default();
            if untrack(can_send) { action.dispatch(Command::Send(untrack(custom))); }
        }>
            <div class="ask-input-row">
                <label>
                    <span class="sr-only">"Message"</span>
                    <textarea node_ref=question_field rows=1 maxlength=8000 required
                        disabled=move || pending_turn.with(Option::is_some)
                        placeholder=move || if active.get().is_some() { "Ask a follow-up…" } else { "Ask a question…" }
                        prop:value=move || question.get()
                        on:input=move |event| edit.run(event_target_value(&event))></textarea>
                </label>
                <Transition>
                    <button type="submit" class="ask-send" disabled=move || !can_send()
                        aria-describedby=move || if pair_unavailable.with(Option::is_some) { Some("graph-pair-error") } else { blocked().map(|_| "chat-send-reason") } title="Send message">
                        <span class="sr-only">"Send message"</span>
                        <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M12 20V4m-7 7 7-7 7 7"/></svg>
                    </button>
                </Transition>
            </div>
            <Transition>
                <div class="ask-controls">
                    <button type="button" class="chat-scope" aria-controls="workspace-sources"
                        on:click=move |_| {
                            evidence.clear(false);
                            panels.sources.set_hidden(false);
                            pane.set(SidePane::Sources);
                            #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
                            request_animation_frame(move || {
                                use wasm_bindgen::JsCast;
                                if let Some(node) = document().get_element_by_id("workspace-sources")
                                    && let Ok(node) = node.dyn_into::<web_sys::HtmlElement>()
                                {
                                    let _ = node.focus();
                                }
                            });
                        }
                        title=move || match scope_mode.get() {
                        Some(ConversationScope::AllReady) => format!("All ready sources · {}", scope.with(Vec::len)),
                        Some(ConversationScope::Fixed) => scope.with(|ids| match ids.as_slice() {
                            [] => "No selected sources are ready".to_owned(),
                            [id] => sources.title(*id).map_or_else(|| "1 selected source".to_owned(), |title| format!("1 selected source · {title}")),
                            ids => format!("{} selected sources", ids.len()),
                        }),
                        None => "Source scope unavailable. Reopen this conversation.".to_owned(),
                    }>
                        <Icon glyph=Glyph::Library/>
                        <span aria-live="polite">{move || match (scope_mode.get(), scope.with(Vec::len)) {
                            (None, _) => "Scope unavailable".to_owned(),
                            (_, 0) => "No sources".to_owned(),
                            (Some(ConversationScope::AllReady), count) => format!("All sources · {count}"),
                            (_, 1) => "1 source".to_owned(),
                            (_, count) => format!("{count} sources"),
                        }}</span>
                    </button>
                    {move || paid.get().and_then(|status| status.chat_retrieval.map(|defaults| view! {
                        <RetrievalControls defaults cohere=status.cohere_key_configured retrieval set_retrieval
                            checks locked=sources_locked model default_reader=status.nvidia_model.unwrap_or_default()/>
                    }))}
                    <Show when=move || paid.with(|status| status.as_ref().is_some_and(|s| s.local_model.is_some()))
                        fallback=move || view! {
                    <label class="chat-model"><span class="sr-only">"Model"</span>
                        <select disabled=move || busy.get() || blocked().is_some()
                            on:change=move |event| {
                                drafts.update(|state| state.model = event_target_value(&event));
                                persist();
                            }>
                            {move || if let Some(default) = paid.get().and_then(|s| s.nvidia_model) {
                                NvidiaModel::CHOICES.map(|choice| view! {
                                    <option value=choice.id() prop:selected=move || NvidiaModel::from_id(model.get()).unwrap_or(default)==choice>
                                        {choice.label()}
                                    </option>
                                }).collect_view().into_any()
                            } else {
                                view! {
                                    <option value="" prop:selected=move || model.get().is_empty() || NvidiaModel::from_id(model.get()).is_some()>"Default model"</option>
                                    {ASK_MODELS.map(|option| view! {
                                        <option value=option.id prop:selected=move || model.get()==option.id>{option.label}</option>
                                    }).collect_view()}
                                }.into_any()
                            }}
                        </select>
                    </label>
                        }
                    >
                        <span class="local-model" title="Configured local model">
                            {move || paid.get().and_then(|status| status.local_model)}
                        </span>
                    </Show>
                </div>
                <Show when=move || index_target.get().is_some()>
                    <div class="chat-index" role="status">
                        {move || match missing.get() {
                            Some(Ok(0)) => "Embedding index ready for the selected sources.".to_owned(),
                            Some(Ok(count)) => {
                                let provider = index_target.get().map(|(model, _)| embedding_name(model)).unwrap_or_default();
                                format!("{count} passages need indexing. Preparing sends their text to {provider} and may use credits.")
                            }
                            Some(Err(e)) => e.to_string(),
                            None => "Checking index…".into(),
                        }}
                        <Show when=move || matches!(missing.get(), Some(Ok(n)) if n > 0)>
                        <button type="button" disabled=move || sources_locked.get() || blocked().is_some()
                            on:click=move |_| if let Some(target) = index_target.get_untracked() { prepare.dispatch(target); }>
                            {move || if prepare.pending().get() { "Preparing…" } else { "Prepare index" }}
                        </button>
                        {move || prepare.value().get().and_then(Result::err).map(|e| view! { <p>{e.to_string()}</p> })}
                        </Show>
                    </div>
                </Show>
                {move || match graph_pair.get() {
                    Some(GraphLaunch::Pair(pair)) => Some(view! {
                        <p class="graph-chat-sources">{pair.map(|id| sources.title(id).unwrap_or_else(|| format!("Paper {id}"))).join(" · ")}</p>
                    }),
                    _ => None,
                }}
                {move || pair_unavailable.get().map(|message| view! { <p id="graph-pair-error" role="status">{message}</p> })}
                <Show when=move || storage_unavailable.get()>
                    <p role="status">"This browser couldn’t save your draft. Copy it before leaving or refreshing."</p>
                </Show>
                <Show when=move || blocked().is_some() || (!busy.get() && !error.with(String::is_empty)) || scope.with(Vec::is_empty)>
                    <div class="ask-unavailable">
                        {move || blocked().map(|reason| view! { <p id="chat-send-reason" role="status">{reason}</p> })}
                        {move || (blocked().is_none() && scope.with(Vec::is_empty) && scope_mode.get().is_some())
                            .then_some("Add a ready source or change your selection in Sources.")}
                        <div class="ask-recovery-links">
                            <a href=format!("/topics/{topic}/search?mode=keyword")>"Search by keyword"</a>
                            {move || blocked().map(|_| view! {
                                <a href="/settings#openai-setup" target="_self">"Settings & usage"</a>
                            })}
                        </div>
                    </div>
                </Show>
            </Transition>
        </form>
    };
    workspace_layout(
        topic,
        sources_view.into_any(),
        chat.into_any(),
        Some(workspace),
    )
}

fn embedding_name(model: ChatEmbedding) -> &'static str {
    match model {
        ChatEmbedding::Nvidia => "NVIDIA Nemotron 3.5 Embed 8B",
        ChatEmbedding::Bge => "Cloudflare BGE-M3",
    }
}

fn reranker_name(model: ChatReranker) -> &'static str {
    match model {
        ChatReranker::Nvidia => "NVIDIA Nemotron 3.5 Rerank 8B",
        ChatReranker::Cohere => "Cohere Rerank v5.0 Pro",
        ChatReranker::Off => "Reranking off",
    }
}

fn check_label(id: &str) -> &'static str {
    use domain::settings::{BGE_M3, COHERE_RERANK, NVIDIA_EMBED, NVIDIA_RERANK};
    match id {
        NVIDIA_EMBED => "NVIDIA Embed 8B",
        BGE_M3 => "Cloudflare BGE-M3",
        NVIDIA_RERANK => "NVIDIA Rerank 8B",
        COHERE_RERANK => "Cohere Rerank v5.0 Pro",
        _ => NvidiaModel::from_id(id).map_or("Unknown model", NvidiaModel::label),
    }
}

type ModelChecks = Action<(), Result<Vec<ModelCheck>, AppError>>;

#[component]
fn ModelHealth(checks: ModelChecks) -> impl IntoView {
    let checking = checks.pending();
    view! {
        <div class="model-health">
            <div class="health-heading">
                <strong>{move || checks.value().with(|last| match last {
                    Some(Ok(rows)) if !checking.get() => {
                        let active = rows.iter().filter(|item| item.status == "Active").count();
                        format!("Last check · {active}/{} active", rows.len())
                    }
                    _ => "Model status".to_owned(),
                })}</strong>
                <button type="button" disabled=move || checking.get()
                    on:click=move |_| { checks.dispatch(()); }>
                    {move || if checking.get() { "Checking…" } else { "Check models" }}
                </button>
            </div>
            <p>"Tests all six models with sample text. May use credits. No documents are sent."</p>
            <div role="status">
                {move || if checking.get() {
                    "Checking providers…".into_any()
                } else {
                    match checks.value().get() {
                        None => "Not checked yet".into_any(),
                        Some(Err(err)) => err.to_string().into_any(),
                        Some(Ok(results)) => view! {
                            <ul aria-label="Last model check">
                                {results.into_iter().map(|item| {
                                    let active = item.status == "Active";
                                    view! {
                                    <li>
                                        <span>{check_label(&item.id)}</span>
                                        <strong class:active=active>{item.status}</strong>
                                        <span>{activity_time(item.elapsed_ms)}</span>
                                    </li>
                                }}).collect_view()}
                            </ul>
                        }.into_any(),
                    }
                }}
            </div>
        </div>
    }
}

#[component]
fn RetrievalControls(
    defaults: ChatRetrieval,
    cohere: bool,
    checks: ModelChecks,
    model: Memo<&'static str>,
    default_reader: NvidiaModel,
    retrieval: Memo<Option<ChatRetrieval>>,
    set_retrieval: Callback<Option<ChatRetrieval>>,
    locked: Signal<bool>,
) -> impl IntoView {
    let current = move || retrieval.get().unwrap_or(defaults);
    let reader = move || NvidiaModel::from_id(model.get()).unwrap_or(default_reader);
    let update = move |next| set_retrieval.run((next != defaults).then_some(next));
    let mut depths = ChatRetrieval::DEPTHS.to_vec();
    if !depths.contains(&defaults.passages) {
        depths.push(defaults.passages);
        depths.sort_unstable();
    }
    view! {
        <details class="chat-retrieval" class:custom=move || retrieval.get().is_some()>
            <summary title="Retrieval, reader, reviewer and synthesis models" aria-label="Retrieval settings">
                <Icon glyph=Glyph::Filter/><span>"Retrieval"</span>
            </summary>
            <fieldset disabled=move || locked.get()>
                <legend class="sr-only">"Retrieval for this conversation"</legend>
                <ModelHealth checks/>
                <label>"Embedding"
                    <select aria-label="Embedding" on:change=move |ev| {
                        let embedding = if event_target_value(&ev) == ChatEmbedding::Bge.id() { ChatEmbedding::Bge } else { ChatEmbedding::Nvidia };
                        update(ChatRetrieval { embedding, ..untrack(current) });
                    }>
                        {[ChatEmbedding::Nvidia, ChatEmbedding::Bge].map(|model| view! {
                            <option value=model.id() prop:selected=move || current().embedding == model>{embedding_name(model)}</option>
                        })}
                    </select>
                </label>
                <label>"Reranking"
                    <select aria-label="Reranking" on:change=move |ev| {
                        let id = event_target_value(&ev);
                        let reranker = if Some(id.as_str()) == ChatReranker::Cohere.id() { ChatReranker::Cohere }
                            else if id == "off" { ChatReranker::Off } else { ChatReranker::Nvidia };
                        update(ChatRetrieval { reranker, ..untrack(current) });
                    }>
                        {[ChatReranker::Nvidia, ChatReranker::Cohere, ChatReranker::Off].map(|model| {
                            let unavailable = model == ChatReranker::Cohere && !cohere;
                            view! {
                                <option value=model.id().unwrap_or("off") disabled=unavailable prop:selected=move || current().reranker == model>
                                    {reranker_name(model)}{if unavailable { " (key required)" } else { "" }}
                                </option>
                            }
                        })}
                    </select>
                </label>
                <label>"Passages per search"
                    <select aria-label="Passages per search" on:change=move |ev| {
                        if let Ok(passages) = event_target_value(&ev).parse() {
                            update(ChatRetrieval { passages, ..untrack(current) });
                        }
                    }>
                        {depths.into_iter().map(|n| view! {
                            <option value=n.to_string() prop:selected=move || current().passages == n>{n}</option>
                        }).collect_view()}
                    </select>
                </label>
                <div class="chat-roles">
                    <strong>{move || format!("Reader · {}", reader().label())}</strong>
                    <p>"Change the reader next to Send. Review checks the answer. Synthesis runs only if reading stalls."</p>
                    {["Reviewer", "Synthesis"].into_iter().map(|role| {
                        let review = role == "Reviewer";
                        let selected = move || if review { current().reviewer } else { current().synthesis };
                        view! {
                            <label>{role}
                                <select aria-label=role on:change=move |event| {
                                    let choice = NvidiaModel::from_id(&event_target_value(&event));
                                    let mut next = untrack(current);
                                    if review { next.reviewer = choice; } else { next.synthesis = choice; }
                                    update(next);
                                }>
                                    <option value="" prop:selected=move || selected().is_none()>"Same as reader"</option>
                                    {NvidiaModel::CHOICES.map(|choice| view! {
                                        <option value=choice.id() prop:selected=move || selected()==Some(choice)>{choice.label()}</option>
                                    })}
                                </select>
                            </label>
                        }
                    }).collect_view()}
                </div>
                <p>"For this chat in this tab. Selected services receive queries or source text and may use credits."</p>
                <button type="button" disabled=move || retrieval.get().is_none()
                    on:click=move |_| set_retrieval.run(None)>"Reset to workspace defaults"</button>
            </fieldset>
        </details>
    }.into_any()
}

#[component]
fn ConversationChoices(
    history: Resource<Result<Vec<ConversationSummary>, AppError>>,
    active: Memo<Option<ConversationId>>,
    #[prop(into)] busy: Signal<bool>,
    open: Callback<ConversationId>,
) -> impl IntoView {
    view! {
        <div class="ask-history-actions">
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
    fn legacy_draft_retains_exact_text_and_fixed_scope() -> serde_json::Result<()> {
        let state: Drafts = serde_json::from_value(serde_json::json!({
            "new_question": "  First line\nSecond line 🌱 ", "new_scope": [3]
        }))?;
        assert_eq!(state.question(), "  First line\nSecond line 🌱 ");
        assert_eq!(state.selected_model(), "");
        assert_eq!(state.scope_mode(), ConversationScope::Fixed);
        assert!(state.receipt.is_none());
        Ok(())
    }

    #[test]
    fn model_survives_draft_restore_and_rejects_stale_options() -> serde_json::Result<()> {
        let mut state = Drafts {
            model: ASK_MODELS[1].id.to_owned(),
            ..Drafts::default()
        };
        state.set_question("Follow up".into());
        state.selected = Some(ConversationId::new(1));
        let mut restored: Drafts = serde_json::from_str(&serde_json::to_string(&state)?)?;
        assert_eq!(restored.selected_model(), ASK_MODELS[1].id);
        restored.model = NvidiaModel::Super.id().to_owned();
        assert_eq!(restored.selected_model(), NvidiaModel::Super.id());
        restored.model = "retired".into();
        assert_eq!(restored.selected_model(), "");
        Ok(())
    }

    #[test]
    fn paper_bookmark_applies_once_and_preserves_its_resumed_thread() {
        let mut drafts = Drafts::default();
        assert!(drafts.apply_paper_bookmark(Some("3".into())));
        assert_eq!(drafts.new_scope, [PaperId::new(3)]);
        let id = ConversationId::new(7);
        drafts.selected = Some(id);
        drafts.set_question("Pick up here".into());
        assert!(!drafts.apply_paper_bookmark(Some("3".into())));
        assert_eq!(drafts.selected, Some(id));
        assert_eq!(drafts.question(), "Pick up here");
        assert!(drafts.apply_paper_bookmark(Some("invalid".into())));
        assert_eq!(drafts.selected, None);
        assert!(drafts.new_scope.is_empty());
        assert_eq!(drafts.scope_mode(), ConversationScope::Fixed);
    }

    #[test]
    fn graph_launch_reopens_the_same_pair_as_a_new_fixed_draft() -> serde_json::Result<()> {
        let mut drafts = Drafts::default();
        let requested = ["3".into(), "7".into()];
        drafts.apply_graph_pair(&requested);
        assert_eq!(drafts.new_scope, [PaperId::new(3), PaperId::new(7)]);
        let saved = ConversationId::new(11);
        drafts.selected = Some(saved);
        drafts.set_question("Keep this work".into());
        drafts.apply_graph_pair(&requested);
        assert_eq!(drafts.selected, None);
        assert_eq!(drafts.question_for(Some(saved)), "Keep this work");
        let mut restored: Drafts = serde_json::from_str(&serde_json::to_string(&drafts)?)?;
        assert_eq!(restored.graph_pair, drafts.graph_pair);
        restored.apply_graph_pair(&["3".into(), "3".into()]);
        assert_eq!(restored.graph_pair, Some(GraphLaunch::Invalid));
        assert_eq!(restored.scope_mode(), ConversationScope::Fixed);
        assert!(restored.new_scope.is_empty());
        Ok(())
    }

    #[test]
    fn recovery_only_clears_the_original_draft_for_the_matching_completed_reply() {
        let topic = TopicId::new(7);
        let id = ConversationId::new(3);
        let message = MessageId::new(9);
        let receipt = Receipt {
            origin: None,
            submitted: " First\nSecond ".into(),
            conversation: id,
            message,
        };
        let mut drafts = Drafts {
            new_question: receipt.submitted.clone(),
            receipt: Some(receipt.clone()),
            ..Drafts::default()
        };
        let mut saved = ConversationView {
            summary: ConversationSummary {
                topic_id: TopicId::new(8),
                id,
                title: "Thread".into(),
            },
            scope_mode: Some(ConversationScope::AllReady),
            scope_paper_ids: vec![],
            messages: vec![],
        };
        assert_eq!(receipt.outcome(&saved, topic), None);
        saved.summary.topic_id = topic;
        saved.messages.push(MessageView {
            id: MessageId::new(8),
            role: MessageRole::Assistant,
            content: "Other answer".into(),
            activity: None,
            outcome: Some(Outcome::Answered),
            flags: vec![],
            citations: vec![],
        });
        assert_eq!(receipt.outcome(&saved, topic), None);
        saved.messages[0].id = message;
        saved.messages[0].outcome = None;
        assert_eq!(receipt.outcome(&saved, topic), None);
        assert_eq!(drafts.question(), " First\nSecond ");
        saved.messages[0].outcome = Some(Outcome::Error);
        assert_eq!(receipt.outcome(&saved, topic), Some(Outcome::Error));
        assert_eq!(drafts.question(), receipt.submitted);
        saved.messages[0].outcome = Some(Outcome::NotFound);
        assert_eq!(receipt.outcome(&saved, topic), Some(Outcome::NotFound));
        drafts.new_question.push_str("edited");
        drafts.clear_submitted(&receipt);
        assert!(drafts.question().ends_with("edited"));
        drafts.new_question.clone_from(&receipt.submitted);
        drafts.clear_submitted(&receipt);
        assert!(drafts.question().is_empty());
    }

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

fn stage_label(stage: AnswerStage) -> String {
    match stage {
        AnswerStage::Searching => "Finding passages",
        AnswerStage::Matched(0) => "No initial matches",
        AnswerStage::Matched(1) => "Found 1 passage",
        AnswerStage::Matched(count) => return format!("Found {count} passages"),
        AnswerStage::SearchingMore => "Searching for more evidence",
        AnswerStage::Reading => "Reading passages",
        AnswerStage::Synthesizing => "Synthesizing evidence",
        AnswerStage::Opening => "Opening related excerpts",
        AnswerStage::Degraded => "Continuing with limited retrieval",
        AnswerStage::Calculating => "Checking a calculation",
        AnswerStage::Revising => "Revising the answer",
        AnswerStage::Reviewing => "Verifying the answer against sources",
    }
    .into()
}

fn activity_time(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else {
        format!("{:.1}s", ms as f64 / 1000.)
    }
}

fn activity_rows(steps: Vec<AnswerStep>) -> impl IntoView {
    steps.into_iter().map(|step| view! {
        <li><span>{stage_label(step.stage)}</span><span class="activity-time" title="Time since the question was sent">"+"{activity_time(step.elapsed_ms)}</span></li>
    }).collect_view()
}

#[component]
fn Turn(topic: TopicId, message: MessageView) -> impl IntoView {
    if message.role == MessageRole::User {
        return view! {<p class="ask-question"><strong>"You"</strong>{message.content}</p>}
            .into_any();
    }
    let id = message.id;
    let activity = message.activity.map(|log| {
        let model = NvidiaModel::from_id(&log.model).map(NvidiaModel::label)
            .or_else(|| ASK_MODELS.iter().find(|m| m.id == log.model).map(|m| m.label))
            .unwrap_or(&log.model).to_owned();
        let outcome = match message.outcome {
            Some(Outcome::Answered) => match message.citations.len() {
                1 => "Answered with 1 citation".to_owned(),
                n => format!("Answered with {n} citations"),
            },
            Some(Outcome::NotFound) => "Insufficient evidence".into(),
            Some(Outcome::RefusedBudget) => "Spending limit reached".into(),
            _ => "Answer failed".into(),
        };
        let total = activity_time(log.elapsed_ms);
        view! {
            <details class="answer-activity">
                <summary><span>"Activity · "{model}</span><span class="activity-time">{total.clone()}</span></summary>
                {log.retrieval.map(|c| view! {
                    <p>{format!("Requested {} · {} · Up to {} passages", embedding_name(c.embedding), reranker_name(c.reranker), c.passages)}</p>
                    <p>{format!("Reviewer · {} / Synthesis if needed · {}",
                        c.reviewer.map_or("Same as reader", NvidiaModel::label),
                        c.synthesis.map_or("Same as reader", NvidiaModel::label))}</p>
                })}
                <ol>
                    {activity_rows(log.steps)}
                    <li><span>{outcome}</span><span class="activity-time">{total}</span></li>
                </ol>
            </details>
        }
    });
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
            <p class="chat-speaker"><BrandMark/>"Paper Graph"</p>
            {activity}
            <CitedText text citations=message.citations/>
            {message.flags.into_iter().map(|flag|view!{<p class="answer-warning">{match flag{
                AnswerFlag::InvalidCitationsRemoved=>"Invalid citations were removed.",
                AnswerFlag::HasUncitedParagraphs=>"Some paragraphs have no supporting citation."
            }}</p>}).collect_view()}
            {(message.outcome==Some(Outcome::Answered)).then(||view!{
                <button type="button" class="icon-button" aria-label="Save as note" title="Save as note"
                    disabled=move ||save.pending().get() ||save.value().with(|v|matches!(v,Some(Ok(_))))
                    on:click=move |_|{save.dispatch(title.clone());}><Icon glyph=Glyph::Bookmark/></button>
                <span role="status">{move ||save.value().get().map(|r|match r{Ok(_)=>"Saved in Notes.".into(),Err(e)=>e.to_string()})}</span>
            })}
        </article>
    }.into_any()
}
