//! Runs background ingestion jobs that turn source files into indexed chunks and graph links.
//!
//! Coordinate extraction, metadata lookup, chunking, embedding, and reference matching.
//! Delegate PDF parsing to the extraction subprocess.

#![forbid(unsafe_code)]

pub mod chunk;
pub mod connect;
pub mod embed;
pub mod import;
pub mod metadata;
mod ocr_recovery;
pub mod pipeline;
pub mod runner;
