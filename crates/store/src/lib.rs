//! Persists notebook data in SQLite through repositories and migrations.
//!
//! Keep the FTS5 index in sync and encode embeddings for storage.
//! Leave retrieval ranking and ingestion orchestration to their respective crates.

#![forbid(unsafe_code)]

pub mod db;
pub mod embedding;
pub mod usage;
