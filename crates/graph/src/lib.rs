//! Builds and lays out the graph of citations, shared references, and similarity between papers.
//!
//! Match references and apply edge overrides. Keep graph calculations independent
//! of network calls and UI rendering.

#![forbid(unsafe_code)]

pub mod connections;
pub mod evidence;
pub mod layout;
pub mod matching;
pub mod results;
mod shared_references;
pub mod similarity;
