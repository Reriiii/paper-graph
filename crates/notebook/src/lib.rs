//! Runs notebook workflows for questions, summaries, comparisons, overviews, and notes.
//!
//! Build prompts that treat source text as data and validate citations in generated answers.
//! Keep HTTP and UI concerns in the web crate.

#![forbid(unsafe_code)]

pub mod agent;
pub mod analysis;
pub mod ask;
mod chart_answer;
mod collection;
pub mod compare;
mod count_difference;
mod evidence;
pub mod link_description;
mod procedure;
pub mod prompt;
mod reasoning;
pub mod validate;
mod verified;
pub mod visual;
