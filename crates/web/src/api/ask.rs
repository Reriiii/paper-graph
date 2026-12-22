//! One JSON object per line, independent of HTTP or UTF-8 chunk boundaries.
use super::library::{WireError, json_server};
use domain::{
    chat::{ConversationSummary, ConversationView},
    dto::AnswerEvent,
    error::AppError,
    ids::{ConversationId, MessageId, PaperId, TopicId},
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
        settings::{ASK_MODELS, ModelProvider, NvidiaModel},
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

/// Ask a scoped question and stream progress.
#[server(input=Json,output=Streaming,endpoint="ask")]
pub async fn ask(
    topic_id: TopicId,
    conversation_id: Option<ConversationId>,
    question: String,
    scope_paper_ids: Option<Vec<PaperId>>,
    model: Option<String>,
    graph_pair: Option<[PaperId; 2]>,
) -> Result<ByteStream, ServerFnError> {
    let app = state().map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(event_stream(move |tx| async move {
        let mut service = app.ask_service().await?;
        if let Some(model) = model {
            let nvidia = NvidiaModel::from_id(&model);
            let openai = ASK_MODELS.iter().any(|option| option.id == model);
            let settings = &mut Arc::make_mut(&mut service.settings).models;
            match (settings.provider, nvidia) {
                (ModelProvider::Nvidia, Some(choice)) => settings.nvidia_model = choice,
                (ModelProvider::OpenAi, _) if openai => settings.answer_model = model,
                // Saved tab preferences can outlive a provider change.
                (ModelProvider::LlamaCpp, _) => {}
                _ if openai || nvidia.is_some() => {}
                _ => {
                    return Err(AppError::validation(
                        "model",
                        "Choose a model from the Ask list.",
                    ));
                }
            }
        }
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
            return service.run_graph_pair(topic_id, pair, question, &tx).await;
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
