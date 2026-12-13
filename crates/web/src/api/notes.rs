//! Streaming analysis, comparison and note endpoints.

use domain::{
    dto::ComparisonTable,
    enums::NoteKind,
    error::AppError,
    ids::{MessageId, NoteId, PaperId, TopicId},
    notes::{Note, NoteSummary},
};
use leptos::{
    prelude::{ServerFnError, server},
    server_fn::codec::{ByteStream, Json, Streaming},
};

use super::library::{WireError, json_server};
#[cfg(feature = "ssr")]
use {
    super::{ask::event_stream, library::state},
    store::notes::NoteRepo,
};

/// Stream a five-section analysis of one ready paper.
#[server(input = Json, output = Streaming, endpoint = "summarize_paper")]
pub async fn summarize_paper(
    topic_id: TopicId,
    paper_id: PaperId,
) -> Result<ByteStream, ServerFnError> {
    let app = state().map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(event_stream(move |tx| async move {
        app.ask_service()
            .await?
            .summarize_paper(topic_id, paper_id, &tx)
            .await
    }))
}

/// Stream an overview of the topic's ready papers.
#[server(input = Json, output = Streaming, endpoint = "topic_overview")]
pub async fn topic_overview(topic_id: TopicId) -> Result<ByteStream, ServerFnError> {
    let app = state().map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(event_stream(move |tx| async move {
        app.ask_service().await?.topic_overview(topic_id, &tx).await
    }))
}

json_server! {
    /// Generate a comparison table with validated citations.
    fn compare_papers(topic_id: TopicId, paper_ids: Vec<PaperId>, aspects: Vec<String>) -> ComparisonTable;
    "compare_papers" {
        state()?.ask_service().await?.compare_papers(topic_id, paper_ids, aspects).await
    }
}

json_server! {
    /// Save a researcher-written note, a validated assistant message or a comparison.
    fn save_note(topic_id: TopicId, kind: NoteKind, title: String, content: Option<String>,
        from_message_id: Option<MessageId>, comparison: Option<ComparisonTable>) -> NoteId;
    "save_note" {
        NoteRepo::new(state()?.db).save(topic_id, kind, title, content, from_message_id, comparison).await
    }
}

json_server! {
    /// List saved notes for a topic.
    fn list_notes(topic_id: TopicId) -> Vec<NoteSummary>;
    "list_notes" {
        Ok(NoteRepo::new(state()?.db).list(topic_id).await?)
    }
}

json_server! {
    /// Load a note with its citation snapshots and current passage links.
    fn get_note(note_id: NoteId) -> Note;
    "get_note" {
        Ok(NoteRepo::new(state()?.db).get(note_id).await?)
    }
}

json_server! {
    /// Rename a note or edit a freeform note.
    fn update_note(note_id: NoteId, title: Option<String>, content: Option<String>) -> ();
    "update_note" {
        NoteRepo::new(state()?.db).update(note_id, title, content).await
    }
}

json_server! {
    /// Delete one note without affecting the original conversation or papers.
    fn delete_note(note_id: NoteId) -> ();
    "delete_note" {
        Ok(NoteRepo::new(state()?.db).delete(note_id).await?)
    }
}
