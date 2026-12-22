//! Provides interfaces and implementations for language models and embedding providers.
//!
//! Meter provider usage and enforce budgets. Leave notebook prompt construction
//! and citation validation to the caller.

#![forbid(unsafe_code)]

pub mod bge;
pub mod groq;
pub mod local;
pub mod metered;
pub mod nvidia;
pub mod openai;
pub mod stub;
pub mod timing;
pub mod traits;
