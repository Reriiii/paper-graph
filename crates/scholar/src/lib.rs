//! Resolves scholarly identifiers and retrieves paper metadata.
//!
//! Cache and rate-limit lookups through arXiv, OpenAlex, and Crossref.
//! Leave citation matching to the graph crate.

#![forbid(unsafe_code)]
