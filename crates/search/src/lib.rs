//! Retrieves relevant source chunks through keyword and semantic ranking.
//!
//! Fuse ranked results, apply filters, and enforce a relevance threshold.
//! Keep retrieval usable without a language model and leave answer generation to the caller.

#![forbid(unsafe_code)]

pub mod hybrid;
pub mod service;
