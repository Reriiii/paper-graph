//! Plain Axum routes that sit beside the Leptos pages and server functions.

pub mod files;
pub mod upload;

use axum::Router;

use crate::server::AppState;

/// All non-Leptos routes. `build_router` merges this once; each task fills its own module.
pub fn router() -> Router<AppState> {
    Router::new().merge(upload::router()).merge(files::router())
}
