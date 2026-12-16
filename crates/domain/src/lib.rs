//! Defines shared identifiers, entities, state transitions, errors, and data transfer types.
//!
//! Keep these definitions free of I/O and independent of UI and transport code.

#![forbid(unsafe_code)]

pub mod chat;
pub mod dto;
pub mod enums;
pub mod error;
pub mod evidence_graph;
pub mod ids;
pub mod notes;
pub mod search;
pub mod settings;
pub mod values;
