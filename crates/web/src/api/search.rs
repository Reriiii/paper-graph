//! The topic passage search server function.

use domain::{
    error::AppError,
    ids::TopicId,
    search::{SearchFilter, SearchMode, SearchResponse},
};
use leptos::{prelude::server, server_fn::codec::Json};

#[cfg(feature = "ssr")]
use super::library::state;
use super::library::{WireError, json_server};

json_server! {
    /// Finds passages in the selected topic, with keyword fallback for unavailable embeddings.
    fn search(
        topic_id: TopicId,
        query: String,
        mode: SearchMode,
        filter: SearchFilter,
        limit: u32,
    ) -> SearchResponse;
    "search" {
        let app = state()?;
        let embedder = (app.model_key_configured || app.settings.models.uses_bge() || (app.settings.models.is_local() && app.settings.models.local_vector_model().is_some())).then_some(app.embedder);
        let service = ::search::service::SearchService::new(app.db, app.settings.as_ref().into(), embedder);
        service.search(topic_id, &query, mode, &filter, limit).await
    }
}
