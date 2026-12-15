//! Extracts pages, text blocks, sections, and references from PDFs.
//!
//! Process untrusted PDF bytes only in a subprocess with explicit resource limits.

#![forbid(unsafe_code)]

pub mod pdf;
mod preview;
pub mod references;
pub mod subprocess;
pub mod visual;
