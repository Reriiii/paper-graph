//! Persists notebook data in SQLite through repositories and migrations.
//!
//! Keep the FTS5 index in sync and encode embeddings for storage.
//! Leave retrieval ranking and ingestion orchestration to their respective crates.

#![forbid(unsafe_code)]

pub mod authors;
pub mod connections;
pub mod conversations;
pub mod db;
pub mod embedding;
pub mod evidence_graph;
pub mod files;
pub mod jobs;
pub mod notes;
pub mod papers;
pub mod passages;
pub mod references;
pub mod scholar_cache;
pub mod timestamp;
pub mod topics;
pub mod usage;
