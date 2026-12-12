//! Resolves scholarly identifiers and retrieves paper metadata.
//!
//! Cache and rate-limit lookups through arXiv, OpenAlex, and Crossref.
//! Leave citation matching to the graph crate.

#![forbid(unsafe_code)]

pub mod arxiv;
pub mod crossref;
pub mod download;
pub mod fixture;
pub mod openalex;
