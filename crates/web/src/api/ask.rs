//! One JSON object per line, independent of HTTP or UTF-8 chunk boundaries.
use super::library::{WireError, json_server};
use domain::{
    chat::{ConversationSummary, ConversationView},
    dto::AnswerEvent,
    error::AppError,
    ids::{ConversationId, MessageId, PaperId, TopicId},
    settings::{ChatEmbedding, ChatRetrieval},
};
use futures::StreamExt;
use leptos::{
    prelude::{ServerFnError, server},
    server_fn::codec::{ByteStream, Json, Streaming},
};
#[cfg(feature = "ssr")]
use {
    super::library::state,
    domain::{
        chat::{ConversationScope, MessageView},
        dto::CitationView,
        settings::{ASK_MODELS, ChatModel, ChatReranker, ModelProvider},
    },
    std::sync::Arc,
    store::{conversations::ConversationRepo, passages::PassageRepo},
    tokio::sync::mpsc,
};

json_server! {
fn list_conversations(topic_id:TopicId)->Vec<ConversationSummary>;
"list_conversations" {
Ok(ConversationRepo::new(state()?.db).list(topic_id).await?.into_iter().map(|c| ConversationSummary{id:c.id,topic_id:c.topic_id,title:c.title}).collect())
}}
json_server! {
fn get_conversation(conversation_id:ConversationId)->ConversationView;
"get_conversation" {
let db=state()?.db;
let c=ConversationRepo::new(db.clone()).get(conversation_id).await?;
let passages=PassageRepo::new(db);
let mut messages=vec![];
for m in c.messages{
let mut citations=Vec::new();
for citation in m.citations{
let s=citation.source;
let paper_id=match s.passage_id {Some(id)=>Some(passages.get(id).await?.paper_id),None=>None};
citations.push(CitationView{marker:s.marker,paper_id,passage_id:s.passage_id,paper_title:s.snapshot_paper_title,page:s.snapshot_page,quote:s.snapshot_quote});
}
messages.push(MessageView{id:m.id,role:m.role,content:m.content,outcome:m.outcome,flags:m.flags,citations,activity:m.activity});
}
let scope_mode = if c.scope_is_fixed { ConversationScope::Fixed } else { ConversationScope::AllReady };
Ok(ConversationView{summary:ConversationSummary{id:c.summary.id,topic_id:c.summary.topic_id,title:c.summary.title},scope_mode:Some(scope_mode),scope_paper_ids:c.scope_paper_ids,messages})
}}
json_server! {
fn delete_conversation(conversation_id:ConversationId)->();
"delete_conversation" {Ok(ConversationRepo::new(state()?.db).delete(conversation_id).await?)}
}

json_server! {
    fn set_conversation_scope(topic_id: TopicId, conversation_id: ConversationId, scope_paper_ids: Option<Vec<PaperId>>) -> ();
    "set_conversation_scope" {
        Ok(ConversationRepo::new(state()?.db).set_scope(conversation_id, topic_id, scope_paper_ids).await?)
    }
}

json_server! {
    fn chat_index(topic_id: TopicId, paper_ids: Vec<PaperId>, embedding: ChatEmbedding, prepare: bool) -> i64;
    "chat_index" {
        let app = state()?;
        if !app.settings.models.is_nvidia() || !ChatEmbedding::CHOICES.contains(&embedding)
            || (app.settings.models.free_only && !domain::settings::free_route(embedding.id()))
            || (prepare && embedding == ChatEmbedding::Nvidia && !app.model_key_configured) {
            return Err(AppError::validation("embedding", "Configure NVIDIA Chat first."));
        }
        let mut ids = paper_ids;
        ids.sort_unstable();
        if ids.is_empty() || ids.windows(2).any(|pair| pair[0] == pair[1])
            || store::papers::PaperRepo::new(app.db.clone()).ready_body_ids(topic_id, &ids).await? != ids
        {
            return Err(AppError::validation("scope", "Choose ready sources in this topic."));
        }
        let passages = PassageRepo::new(app.db);
        if prepare {
            let config = ingest::embed::EmbedConfig { model: embedding.id().into() };
            let embedder = crate::api::health::probes::IndexEmbedder {
                inner: app.embedder, checks: app.model_checks, manual: true,
            };
            for &id in &ids {
                ingest::embed::embed_paper_local(&embedder, &passages, id, &config)
                    .await.map_err(|error| {
                        let message = match error {
                            ingest::pipeline::StageError::EmbeddingUnavailable =>
                                "Embedding unavailable. Check provider status and credentials, then retry. Completed batches are saved.".into(),
                            _ => error.user_message(),
                        };
                        AppError::validation("embedding", message)
                    })?;
            }
        }
        Ok(passages.missing_model_count(topic_id, &ids, embedding.id()).await?)
    }
}

/// Ask a scoped question and stream progress.
#[server(input=Json,output=Streaming,endpoint="ask")]
pub async fn ask(
    topic_id: TopicId,
    conversation_id: Option<ConversationId>,
    question: String,
    scope_paper_ids: Option<Vec<PaperId>>,
    model: Option<String>,
    graph_pair: Option<[PaperId; 2]>,
    retrieval: Option<ChatRetrieval>,
) -> Result<ByteStream, ServerFnError> {
    let app = state().map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(event_stream(move |tx| async move {
        let mut service = app.ask_service().await?;
        if service.settings.models.free_only && service.settings.models.is_nvidia() {
            let blocked = model
                .as_deref()
                .is_some_and(|id| id != "auto" && !domain::settings::free_route(id))
                || retrieval.is_some_and(|c| {
                    !matches!(
                        c.embedding,
                        ChatEmbedding::Nvidia
                            | ChatEmbedding::Keyword
                            | ChatEmbedding::Auto
                            | ChatEmbedding::Sparse
                    ) || !matches!(
                        c.reranker,
                        ChatReranker::Nvidia
                            | ChatReranker::Off
                            | ChatReranker::Auto
                            | ChatReranker::Local
                    ) || [c.reviewer, c.synthesis]
                        .into_iter()
                        .flatten()
                        .any(|m| !domain::settings::free_route(m.id()))
                });
            if blocked {
                return Err(AppError::validation(
                    "model",
                    "Free-only mode blocks a saved selection. Reset chat to Auto or choose a free model.",
                ));
            }
        }
        use super::health::probes;
        if service.settings.models.is_nvidia() {
            service.model = Arc::new(probes::ObservedChat {
                source: match (conversation_id, scope_paper_ids.as_deref()) {
                    (None, Some([paper])) => Some((app.db.clone(), *paper)),
                    _ => None,
                },
                model: service.model,
                checks: app.model_checks.clone(),
            });
        }
        if let Some(choice) = retrieval {
            let settings = Arc::make_mut(&mut service.settings);
            if !settings.models.is_nvidia()
                || (!ChatRetrieval::DEPTHS.contains(&choice.passages)
                    && choice.passages != settings.retrieval.passages_per_answer)
            {
                return Err(AppError::validation(
                    "retrieval",
                    "Choose supported chat retrieval settings.",
                ));
            }
            if choice.reranker == domain::settings::ChatReranker::Cohere
                && !app.cohere_key_configured
            {
                return Err(AppError::validation(
                    "reranker",
                    "Configure the Cohere API key or choose another reranker.",
                ));
            }
            settings.retrieval.chat = Some(choice);
        }
        let auto_reader = service.settings.models.is_nvidia() && model.as_deref() == Some("auto");
        if let Some(model) = model {
            let hosted = ChatModel::from_id(&model);
            let openai = ASK_MODELS.iter().any(|option| option.id == model);
            let settings = Arc::make_mut(&mut service.settings);
            match (settings.models.provider, hosted) {
                (ModelProvider::Nvidia, None) if model == "auto" => {
                    service.key_configured = true;
                }
                (ModelProvider::Nvidia, Some(choice)) => {
                    settings.retrieval.reader = Some(choice);
                    service.key_configured |=
                        !matches!(choice, ChatModel::Super | ChatModel::Ultra);
                }
                (ModelProvider::OpenAi, _) if openai => settings.models.answer_model = model,
                // Saved tab preferences can outlive a provider change.
                (ModelProvider::LlamaCpp, _) => {}
                _ if openai || hosted.is_some() || model == "auto" => {}
                _ => {
                    return Err(AppError::validation(
                        "model",
                        "Choose a model from the Ask list.",
                    ));
                }
            }
        }
        let automatic = auto_reader
            || retrieval.is_some_and(|c| {
                c.embedding == ChatEmbedding::Auto || c.reranker == ChatReranker::Auto
            });
        let select: notebook::ask::AutoSelection = Box::new(move |ids, mut settings| {
            Box::pin(async move {
                let selected = Arc::make_mut(&mut settings);
                if let Some(choice) = selected.retrieval.chat.as_mut() {
                    if choice.embedding == ChatEmbedding::Auto {
                        choice.embedding = probes::embedding(&app, topic_id, &ids).await?;
                    }
                    if choice.reranker == ChatReranker::Auto {
                        choice.reranker = probes::ranking(&app, choice.embedding).await;
                    }
                }
                if auto_reader {
                    selected.retrieval.reader = Some(probes::reader(&app).await?);
                }
                Ok(settings)
            })
        });
        if let Some(pair) = graph_pair {
            if conversation_id.is_some()
                || pair[0] == pair[1]
                || pair.iter().any(|id| id.get() <= 0)
                || scope_paper_ids.as_deref() != Some(pair.as_slice())
            {
                return Err(AppError::validation(
                    "scope",
                    "Choose two papers for a new graph conversation.",
                ));
            }
            if automatic {
                service.settings = select(pair.to_vec(), service.settings).await?;
            }
            return service.run_graph_pair(topic_id, pair, question, &tx).await;
        }
        if automatic {
            return service
                .run_auto(
                    topic_id,
                    conversation_id,
                    question,
                    scope_paper_ids.unwrap_or_default(),
                    select,
                    &tx,
                )
                .await;
        }
        service
            .run(
                topic_id,
                conversation_id,
                question,
                scope_paper_ids.unwrap_or_default(),
                None,
                &tx,
            )
            .await
    }))
}

#[cfg(feature = "ssr")]
pub(crate) fn event_stream<F, Fut>(run: F) -> ByteStream
where
    F: FnOnce(mpsc::Sender<AnswerEvent>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<(), AppError>> + Send + 'static,
{
    let (tx, rx) = mpsc::channel(16);
    tokio::spawn(async move {
        if let Err(error) = run(tx.clone()).await {
            let _ = tx.send(AnswerEvent::Failed { error }).await;
        }
    });
    ByteStream::new(futures::stream::unfold(rx, |mut rx| async move {
        let event = rx.recv().await?;
        let bytes = serde_json::to_vec(&event)
            .map(|mut v| {
                v.push(b'\n');
                v
            })
            .map_err(|_| ServerFnError::new("Could not encode this answer."));
        Some((bytes, rx))
    }))
}

/// Forward progress, including the persisted `Started` IDs. Return those IDs on completion.
pub async fn read_stream(
    stream: ByteStream,
    mut on_event: impl FnMut(AnswerEvent),
) -> Result<(ConversationId, MessageId), String> {
    let stream = stream.into_inner();
    futures::pin_mut!(stream);
    let mut line = Vec::new();
    let mut ids = None;
    while let Some(chunk) = stream.next().await {
        for byte in chunk.map_err(|_| "Connection interrupted. Try again.")? {
            if byte != b'\n' {
                if line.len() >= 8_000_000 {
                    return Err("Answer event too large.".into());
                }
                line.push(byte);
                continue;
            }
            let event: AnswerEvent =
                serde_json::from_slice(&line).map_err(|_| "Invalid answer stream.")?;
            line.clear();
            match &event {
                AnswerEvent::Started {
                    conversation_id,
                    message_id,
                } => ids = Some((*conversation_id, *message_id)),
                AnswerEvent::Failed { error } => return Err(error.to_string()),
                AnswerEvent::Completed { .. } => {
                    on_event(event);
                    return ids.ok_or_else(|| "Missing answer identifier.".into());
                }
                _ => {}
            }
            on_event(event);
        }
    }
    Err("The answer was interrupted. Try again.".into())
}
