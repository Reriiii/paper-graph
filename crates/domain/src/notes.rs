//! Saved analyses and researcher-authored notes.
use crate::{
    dto::{CitationView, ComparisonTable},
    enums::NoteKind,
    ids::{MessageId, NoteId, TopicId},
};
use crate::{error::AppError, ids::PaperId};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use time::OffsetDateTime;

/// An item in the topic's list of saved notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteSummary {
    /// ID of the saved note.
    pub id: NoteId,
    /// Owning topic.
    pub topic_id: TopicId,
    /// Researcher-selected title.
    pub title: String,
    /// Source of the note's contents.
    pub kind: NoteKind,
    /// Time of the most recent edit.
    #[serde(with = "time::serde::rfc3339")]
    pub updated_at: OffsetDateTime,
}

/// A saved note with independent citation snapshots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Metadata for listing and editing.
    #[serde(flatten)]
    pub summary: NoteSummary,
    /// The original message, if it still exists.
    pub source_message_id: Option<MessageId>,
    /// Saved Markdown, or an empty string for a comparison.
    pub content: String,
    /// The structured comparison, with each cell's citations resolved on read.
    pub comparison: Option<ComparisonTable>,
    /// Snapshots with optional live links to passages.
    pub citations: Vec<CitationView>,
    /// Original save time.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// Enforce the same comparison limits at generation and save time.
///
/// # Errors
/// Returns a validation error for invalid counts, duplicates or malformed aspect names.
pub fn validate_selection(papers: &[PaperId], aspects: &[String]) -> Result<(), AppError> {
    if !(2..=8).contains(&papers.len())
        || papers.iter().collect::<HashSet<_>>().len() != papers.len()
    {
        return Err(AppError::validation(
            "paper_ids",
            "Select two to eight different papers.",
        ));
    }
    if !(1..=8).contains(&aspects.len())
        || aspects.iter().any(|s| {
            s.trim().is_empty() || s.chars().count() > 100 || s.chars().any(char::is_control)
        })
        || aspects
            .iter()
            .map(|s| s.trim().to_lowercase())
            .collect::<HashSet<_>>()
            .len()
            != aspects.len()
    {
        return Err(AppError::validation(
            "aspects",
            "Enter one to eight different aspects of up to 100 characters each.",
        ));
    }
    Ok(())
}
