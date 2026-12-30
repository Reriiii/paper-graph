use super::*;
use crate::api::settings::{ocr_status, update_settings};

pub(super) fn embedding_name(model: ChatEmbedding) -> &'static str {
    match model {
        ChatEmbedding::Auto => "Auto",
        ChatEmbedding::Nvidia => "NVIDIA · Nemotron 3.5 Embed 8B",
        ChatEmbedding::Bge => "Cloudflare · BGE-M3",
        ChatEmbedding::Large => "Cloudflare · BGE Large EN",
        ChatEmbedding::Kaggle => "Kaggle · Qwen3 Embed 0.6B",
        ChatEmbedding::Keyword => "Keyword search",
        ChatEmbedding::Sparse => "Local sparse vectors",
    }
}

pub(super) fn reranker_name(model: ChatReranker) -> &'static str {
    match model {
        ChatReranker::Auto => "Auto",
        ChatReranker::Nvidia => "NVIDIA · Nemotron 3.5 Rerank 8B",
        ChatReranker::Bge => "Cloudflare · BGE Reranker",
        ChatReranker::Cohere => "Cohere · Rerank v5.0 Pro",
        ChatReranker::Kaggle => "Kaggle · BGE Reranker",
        ChatReranker::Off => "Off",
        ChatReranker::Local => "Local term ranking",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    Settings,
    Reader,
    Embedding,
    Reranking,
    Reviewer,
    Synthesis,
    Ocr,
}

impl Panel {
    fn title(self) -> &'static str {
        match self {
            Self::Settings => "Chat settings",
            Self::Reader => "Reader",
            Self::Embedding => "Embedding",
            Self::Reranking => "Reranking",
            Self::Reviewer => "Reviewer",
            Self::Synthesis => "Synthesis",
            Self::Ocr => "PDF text & OCR",
        }
    }
}

#[component]
fn Health(id: &'static str) -> impl IntoView {
    let check = Action::new(move |_: &()| check_chat_model(id.to_owned()));
    Effect::new(move |_| {
        check.dispatch(());
    });
    view! {
        <small role="status" class:online=move || matches!(check.value().get(),Some(Ok(c)) if c.status=="Active")>
            {move || match check.value().get() {
                Some(Ok(c)) if c.elapsed_ms>0 => format!("{} · {} ms",c.status,c.elapsed_ms),
                Some(Ok(c))=>c.status, Some(Err(_))=>"Check failed".into(), None=>"Checking…".into()
            }}
        </small>
    }
}

#[component]
fn OcrOptions(back: Callback<()>) -> impl IntoView {
    let pending = RwSignal::new(None::<bool>);
    let mode = Action::new(move |disabled: &Option<bool>| {
        let value = *disabled;
        async move {
            if value.is_some() {
                update_settings(None, None, None, None, value).await?;
            }
            ocr_status().await
        }
    });
    Effect::new(move |_| {
        mode.dispatch(None);
    });
    Effect::new(move |_| {
        if mode.version().get() > 1 && matches!(mode.value().get(), Some(Ok(_))) {
            back.run(());
        }
    });
    view! {
        <p>"Applies to future PDF extractions across this workspace. Existing sources stay unchanged."</p>
        {move || match mode.value().get(){
            Some(Ok((off,status)))=>view!{
                <button type="button" aria-pressed=move ||(!pending.get().unwrap_or(off)).to_string() disabled=move || mode.pending().get()
                    on:click=move |_|pending.set(off.then_some(false))>
                    <span>"Auto · PP-OCRv4"<em>"Local OCR for sparse pages"</em></span><small>{status}</small>
                </button>
                <button type="button" aria-pressed=move ||pending.get().unwrap_or(off).to_string() disabled=move || mode.pending().get()
                    on:click=move |_|pending.set((!off).then_some(true))>"Native PDF text only"</button>
                <div class="model-actions">
                    <button type="button" disabled=move ||mode.pending().get() on:click=move |_|back.run(())>"Cancel"</button>
                    <button type="button" class="model-confirm" disabled=move ||pending.get().is_none() || mode.pending().get()
                        on:click=move |_|{mode.dispatch(pending.get_untracked());}>
                        {move ||if mode.pending().get(){"Saving…"}else{"Confirm"}}
                    </button>
                </div>
            }.into_any(),
            Some(Err(e))=>view!{<p role="alert">{e.to_string()}</p>}.into_any(),
            None=>view!{<p role="status">"Checking installation…"</p>}.into_any()
        }}
    }
}

type IndexTarget = (ChatEmbedding, Vec<PaperId>);

pub(super) fn index_counts(
    topic: TopicId,
    index_target: Memo<Option<IndexTarget>>,
    prepare: Action<IndexTarget, Result<i64, AppError>>,
) -> Signal<Option<Result<i64, AppError>>> {
    let index_request = move || (index_target.get(), prepare.version().get());
    let counts = Resource::new(index_request, move |key| async move {
        let count = match &key.0 {
            Some((embedding, ids)) => chat_index(topic, ids.clone(), *embedding, false).await,
            None => Ok(0),
        };
        (key, count)
    });
    // A resource retains the previous result while the next request is in flight.
    Signal::derive(move || {
        let request = index_request();
        counts.with(|last| {
            last.as_ref()
                .filter(|(key, _)| *key == request)
                .map(|(_, count)| count.clone())
        })
    })
}

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
const HIDE_NOTICE: &str = "paper-graph:hide-index-notice";

#[component]
pub(super) fn ModelPicker(
    topic: TopicId,
    scope: Memo<Vec<PaperId>>,
    defaults: ChatRetrieval,
    free_only: bool,
    locked: Signal<bool>,
    model: Memo<&'static str>,
    retrieval: Memo<Option<ChatRetrieval>>,
    set_retrieval: Callback<Option<ChatRetrieval>>,
    drafts: RwSignal<Drafts>,
    save: Callback<()>,
    missing: Signal<Option<Result<i64, AppError>>>,
    index_target: Memo<Option<IndexTarget>>,
    prepare: Action<IndexTarget, Result<i64, AppError>>,
) -> impl IntoView {
    use Panel::*;
    let hide_notice = RwSignal::new(false);
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    if let Ok(Some(storage)) = window().local_storage()
        && let Ok(Some(value)) = storage.get_item(HIDE_NOTICE)
    {
        hide_notice.set(value == "true");
    }
    let dismiss = move |_| {
        hide_notice.set(true);
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        if let Ok(Some(storage)) = window().local_storage() {
            let _ = storage.set_item(HIDE_NOTICE, "true");
        }
    };
    let dialog = NodeRef::<html::Dialog>::new();
    let panel = RwSignal::new(None::<Panel>);
    let pending = RwSignal::new(None::<&'static str>);
    let direct_reader = RwSignal::new(false);
    let open = move |p| {
        pending.set(None);
        direct_reader.set(p == Reader && panel.get_untracked().is_none());
        panel.set(Some(p));
        if let Some(el) = dialog.get_untracked()
            && !el.open()
        {
            let _ = el.show_modal();
        }
    };
    let close = move || {
        if let Some(el) = dialog.get_untracked() {
            el.close();
        }
    };
    let current = move || {
        retrieval
            .get()
            .unwrap_or_else(|| ChatRetrieval::automatic(defaults.passages))
    };
    let reader = move || ChatModel::from_id(model.get());
    let label = |m: Option<ChatModel>| m.map_or("Auto", ChatModel::label);
    let set_reader = move |m: Option<ChatModel>| {
        drafts.update(|s| s.model = m.map_or("", ChatModel::id).to_owned());
        save.run(());
    };
    let needs = move || index_target.get().is_some() && !matches!(missing.get(), Some(Ok(0)));
    let back = move || {
        if direct_reader.get_untracked() {
            close();
        } else {
            open(Settings);
        }
    };
    let preview = Memo::new(move |_| {
        if panel.get() != Some(Embedding) || scope.with(Vec::is_empty) {
            return None;
        }
        let id = pending.get()?;
        let embedding = ChatEmbedding::CHOICES.into_iter().find(|m| m.id() == id)?;
        Some((embedding, scope.get()))
    });
    let preview_counts = index_counts(topic, preview, prepare);
    let show_index = move || {
        panel.get() == Some(Embedding)
            && if pending.get().is_some() {
                preview.get().is_some()
            } else {
                index_target.get().is_some()
            }
    };
    let show_actions = move || match panel.get() {
        Some(Embedding) => pending.get().is_some() || !needs(),
        Some(Reader | Reranking | Reviewer | Synthesis) => true,
        _ => false,
    };
    let count = move || {
        if pending.get().is_some() {
            preview_counts.get()
        } else {
            missing.get()
        }
    };
    let settings = move || {
        let mut depths = ChatRetrieval::DEPTHS.to_vec();
        if !depths.contains(&defaults.passages) {
            depths.push(defaults.passages);
            depths.sort_unstable();
        }
        view!{
            { [Reader,Embedding,Reranking,Reviewer,Synthesis,Ocr].into_iter().map(move |p|view!{
                <button type="button" on:click=move |_|open(p)>
                    {p.title()}<span class="model-value">{move ||match p {
                        Reader=>label(reader()), Embedding=>embedding_name(current().embedding),
                        Reranking=>reranker_name(current().reranker),Reviewer=>label(current().reviewer),
                        Synthesis=>label(current().synthesis),Ocr=>"Workspace",Settings=>""
                    }}</span><Icon glyph=Glyph::Chevron/>
                </button>
            }).collect_view()}
            <div class="model-depth" role="group" aria-label="Passages per search"><span>"Passages per search"</span>
                {depths.into_iter().map(move |n|view!{
                    <button type="button" aria-pressed=move || (current().passages==n).to_string()
                        on:click=move |_|set_retrieval.run(Some(ChatRetrieval{passages:n,..untrack(current)}))>{n}</button>
                }).collect_view()}
            </div>
            <button type="button" class="model-reset" on:click=move |_|{set_reader(None);set_retrieval.run(None);}>"Reset chat to Auto"</button>
        }.into_any()
    };
    let confirm = move |_| {
        let (Some(p), Some(id)) = (panel.get_untracked(), pending.get_untracked()) else {
            return;
        };
        let mut c = untrack(current);
        let m = ChatModel::from_id(id);
        match p {
            Reader => {
                set_reader(m);
                back();
                return;
            }
            Reviewer => c.reviewer = m,
            Synthesis => c.synthesis = m,
            Embedding => {
                c.embedding = ChatEmbedding::CHOICES
                    .into_iter()
                    .chain([ChatEmbedding::Sparse])
                    .find(|v| v.id() == id)
                    .unwrap_or(ChatEmbedding::Auto)
            }
            Reranking => {
                c.reranker = if id == "off" {
                    ChatReranker::Off
                } else {
                    ChatReranker::CHOICES
                        .into_iter()
                        .chain([ChatReranker::Local])
                        .find(|v| v.id() == Some(id))
                        .unwrap_or(ChatReranker::Auto)
                }
            }
            _ => return,
        }
        let prepare_here = untrack(|| preview.get().is_some() && !matches!(count(), Some(Ok(0))));
        set_retrieval.run(Some(c));
        pending.set(None);
        if !prepare_here {
            open(Settings);
        }
    };
    let options = move |p: Panel| {
        let selected = move || match p {
            Embedding => current().embedding.id(),
            Reranking => current().reranker.id().unwrap_or("off"),
            Reviewer => current().reviewer.map_or("auto", ChatModel::id),
            Synthesis => current().synthesis.map_or("auto", ChatModel::id),
            _ => reader().map_or("auto", ChatModel::id),
        };
        let mut rows = vec![("auto", "Auto")];
        let hint = match p {
            Embedding => {
                let prefer_bge = defaults.embedding == ChatEmbedding::Bge;
                rows.extend(
                    ChatEmbedding::priority(prefer_bge).map(|v| (v.id(), embedding_name(v))),
                );
                if free_only {
                    rows.push((
                        ChatEmbedding::Sparse.id(),
                        embedding_name(ChatEmbedding::Sparse),
                    ));
                    "Use a ready NVIDIA index, then local sparse vectors"
                } else if prefer_bge {
                    "Prefer a ready BGE-M3 index, then other indexes or keywords"
                } else {
                    "Use a ready index, then keyword search"
                }
            }
            Reranking => {
                let prefer_cohere = defaults.reranker == ChatReranker::Cohere;
                rows.extend(
                    ChatReranker::priority(prefer_cohere, ChatEmbedding::Auto)
                        .iter()
                        .map(|&v| (v.id().unwrap_or("off"), reranker_name(v))),
                );
                if free_only {
                    rows.push(("local-terms", reranker_name(ChatReranker::Local)));
                }
                rows.push(("off", "Off"));
                if free_only {
                    "NVIDIA, then local term ranking"
                } else if prefer_cohere {
                    "Cohere first, including for keyword matches. Off skips reranking."
                } else {
                    "NVIDIA → Cloudflare → Cohere → Kaggle → Off"
                }
            }
            _ => {
                rows.extend(ChatModel::CHOICES.map(|v| (v.id(), v.label())));
                match p {
                    Reviewer => "Use the reader to check answers",
                    Synthesis => "Use the reader when reading stalls",
                    _ if free_only => "NVIDIA only",
                    _ => "NVIDIA → Groq → OpenRouter → Kaggle",
                }
            }
        };
        view! {
            {rows.into_iter().filter(move |(id,_)| !free_only || matches!(*id,"auto"|"keyword"|"off"|"local-sparse"|"local-terms") || domain::settings::free_route(id)).map(move |(id,name)|view!{
                <button type="button" aria-pressed=move ||(pending.get().unwrap_or_else(selected)==id).to_string()
                    on:click=move |_|pending.set((id!=untrack(selected)).then_some(id))>
                    <span>{name}{(id=="auto").then(||view!{<em>{hint}</em>})}</span>
                    {(!free_only && !matches!(id,"auto"|"off") && !matches!(ChatModel::from_id(id), Some(ChatModel::Gemini | ChatModel::GlmFree))).then(||view!{<Health id/>})}
                </button>
            }).collect_view()}
            <p>{if free_only { "Free only · Auto uses NVIDIA. Selecting another service shares the question and evidence with it. Use free accounts only. A different reviewer reads independently before checking the draft." } else { "Checks use sample text and may use credits. Results are cached for one minute." }}</p>
        }
        .into_any()
    };
    view! {
        <button type="button" class="model-trigger" aria-label="Retrieval settings" aria-haspopup="dialog"
            disabled=move ||locked.get() on:click=move |_|open(Settings)>
            <Icon glyph=Glyph::Filter/><span>{move ||if needs(){"Prepare index"}else{"Retrieval"}}</span>
        </button>
        <button type="button" class="model-trigger reader-trigger" aria-label="Reader model" aria-haspopup="dialog"
            disabled=move ||locked.get() on:click=move |_|open(Reader)>
            <span>{move ||label(reader())}</span><Icon glyph=Glyph::Chevron/>
        </button>
        <dialog node_ref=dialog class="model-picker" aria-labelledby="model-heading" on:close=move |_|{pending.set(None);panel.set(None);}>
            <header>
                <button type="button" class="icon-button" aria-label="Back to settings" hidden=move ||panel.get()==Some(Settings)
                    on:click=move |_|open(Settings)><Icon glyph=Glyph::Back/></button>
                <strong id="model-heading">{move ||panel.get().map(Panel::title)}</strong>
                <button type="button" class="icon-button" aria-label="Close settings" autofocus on:click=move |_|close()><Icon glyph=Glyph::Close/></button>
            </header>
            <fieldset disabled=move ||locked.get()>
                {move ||panel.get().map(|p|match p {
                    Settings=>settings(),Ocr=>view!{<OcrOptions back=Callback::new(move |()|open(Settings))/>}.into_any(),_=>options(p)
                })}
                <Show when=show_index>
                    <div class="model-index" role="status">
                        {move ||match count(){
                            Some(Ok(0))=>view!{<p>"Index ready for selected sources."</p>}.into_any(),
                            Some(Ok(n))=>view!{
                                <Show when=move ||!hide_notice.get()>
                                    <p>{move ||format!("Preparing sends {} passages to {} and may use credits.",n,embedding_name(preview.get().map_or_else(||current().embedding,|v|v.0)))}</p>
                                    <label><input type="checkbox" on:change=dismiss/>"Don’t show this again"</label>
                                </Show>
                                <Show when=move ||hide_notice.get() && pending.get().is_some()>
                                    <p>{format!("{n} passages need indexing.")}</p>
                                </Show>
                                <Show when=move ||pending.get().is_none()>
                                <button type="button" on:click=move |_|if let Some(target)=index_target.get_untracked(){prepare.dispatch(target);}>
                                    {move ||if prepare.pending().get(){"Preparing…".into()}else{format!("Prepare {n} passages")}}
                                </button>
                                {move ||prepare.value().get().and_then(Result::err).map(|e|view!{<p>{e.to_string()}</p>})}
                                </Show>
                            }.into_any(),
                            Some(Err(e))=>view!{<p>{e.to_string()}</p>}.into_any(),
                            None=>view!{<p>"Checking index…"</p>}.into_any()
                        }}
                    </div>
                </Show>
                <Show when=show_actions>
                    <div class="model-actions">
                        <button type="button" on:click=move |_|back()>"Cancel"</button>
                        <button type="button" class="model-confirm" disabled=move ||pending.get().is_none() || (preview.get().is_some() && count().is_none())
                            on:click=confirm>"Confirm"</button>
                    </div>
                </Show>
            </fieldset>
        </dialog>
    }.into_any()
}
