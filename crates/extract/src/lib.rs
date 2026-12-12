//! Extracts pages, text blocks, sections, and references from PDFs.
//!
//! Process untrusted PDF bytes only in a subprocess with explicit resource limits.

#![forbid(unsafe_code)]

pub mod pdf;
pub mod references;
pub mod subprocess;
