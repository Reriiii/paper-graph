//! Defines shared identifiers, entities, state transitions, errors, and data transfer types.
//!
//! Keep these definitions free of I/O and independent of UI and transport code.

#![forbid(unsafe_code)]

pub mod dto;
pub mod enums;
pub mod error;
pub mod ids;
pub mod settings;
pub mod values;
