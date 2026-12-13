//! Structured analyses share the retrieval, streaming and citation checks used for questions.

use domain::{
    dto::AnswerEvent,
    error::AppError,
    ids::{PaperId, TopicId},
};
use tokio::sync::mpsc::Sender;

use crate::{ask::AskService, validate::ValidatedAnswer};

const SUMMARY: &str = "Summarize this paper in exactly five paragraphs. Start each paragraph with its label and a colon, in this order: Problem, Method, Data, Findings, Limitations. Write one concise cited statement per paragraph, with the marker in that paragraph. For missing information, say that the supplied passages do not report it and cite the passages checked.";
const OVERVIEW: &str = "Review this topic in exactly three paragraphs. Start each paragraph with its label and a colon, in this order: Themes, Groups of papers, Open questions. Describe the main themes, group related papers and identify open questions. Cite each statement in its paragraph. For missing information, say that the supplied passages do not report it and cite the passages checked.";

impl AskService {
    /// Generate a five-part summary scoped to one paper.
    ///
    /// # Errors
    /// Returns an error for invalid scopes, provider failures, invalid sections or interrupted streams.
    pub async fn summarize_paper(
        &self,
        topic_id: TopicId,
        paper_id: PaperId,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        self.run(
            topic_id,
            None,
            "Summarize the problem, method, data, findings and limitations of this paper.".into(),
            vec![paper_id],
            Some(SUMMARY),
            tx,
        )
        .await
    }

    /// Generate a cited overview using the topic's ready papers.
    ///
    /// # Errors
    /// Returns an error for invalid scopes, provider failures, invalid sections or interrupted streams.
    pub async fn topic_overview(
        &self,
        topic_id: TopicId,
        tx: &Sender<AnswerEvent>,
    ) -> Result<(), AppError> {
        self.run(
            topic_id,
            None,
            "What themes, groups of related papers and open questions emerge in this topic?".into(),
            vec![],
            Some(OVERVIEW),
            tx,
        )
        .await
    }
}

/// Check section labels and coverage *after* unknown markers have been stripped.
pub(crate) fn validate_sections(answer: &ValidatedAnswer, purpose: &str) -> Result<(), AppError> {
    let labels: &[&str] = match purpose {
        SUMMARY => &["Problem", "Method", "Data", "Findings", "Limitations"],
        OVERVIEW => &["Themes", "Groups of papers", "Open questions"],
        _ => return Err(AppError::validation("analysis", "Unknown analysis type.")),
    };
    let invalid = || AppError::ModelUnavailable {
        reason: "The analysis was missing a section or a citation. Try generating it again.".into(),
    };
    if answer
        .flags
        .contains(&domain::enums::AnswerFlag::HasUncitedParagraphs)
    {
        return Err(invalid());
    }
    let normalized = answer.text.replace("\r\n", "\n");
    let mut paragraphs = normalized
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty());
    for label in labels {
        let paragraph = paragraphs.next().ok_or_else(invalid)?;
        let (heading, body) = paragraph.split_once(':').ok_or_else(invalid)?;
        let heading = heading.trim_matches(|c: char| c == '*' || c == '#' || c.is_whitespace());
        if !heading.eq_ignore_ascii_case(label) || !body.contains("[S") {
            return Err(invalid());
        }
    }
    if paragraphs.next().is_some() {
        return Err(invalid());
    }
    Ok(())
}
