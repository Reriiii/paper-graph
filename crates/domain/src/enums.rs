//! Domain enums and the paper status state machine.

use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A text value that does not match any variant of a domain enum.
#[derive(Debug, PartialEq, Eq, Error)]
#[error("invalid {enum_name} value {value:?}")]
pub struct ParseEnumError {
    enum_name: &'static str,
    value: String,
}

// Define each variant and its persisted spelling together so both text conversions agree.
macro_rules! text_enum {
    (
        $(#[$enum_doc:meta])*
        pub enum $name:ident {
            $($(#[$variant_doc:meta])* $variant:ident => $text:literal),+ $(,)?
        }
    ) => {
        $(#[$enum_doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$variant_doc])* $variant),+
        }

        impl $name {
            #[cfg(test)]
            const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            /// Returns the canonical text used in storage and JSON.
            #[must_use]
            pub const fn as_str(&self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl FromStr for $name {
            type Err = ParseEnumError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ParseEnumError {
                        enum_name: stringify!($name),
                        value: value.to_owned(),
                    }),
                }
            }
        }
    };
}

text_enum! {
    /// A paper's status in the ingestion pipeline.
    ///
    /// Under R10, `Processing` never survives a restart. On startup the job runner
    /// changes it to `Failed` with the reason "Processing was interrupted".
    pub enum PaperStatus {
        /// Bibliographic metadata is available and the paper has no PDF.
        MetadataOnly => "metadata_only",
        /// The paper is queued for ingestion or being ingested.
        Processing => "processing",
        /// Ingestion completed and the paper is available for retrieval.
        Ready => "ready",
        /// Ingestion failed or was interrupted.
        Failed => "failed",
    }
}

impl PaperStatus {
    /// Returns whether a newly added paper can start in this status.
    #[must_use]
    pub const fn is_valid_initial(self) -> bool {
        matches!(self, Self::MetadataOnly | Self::Processing)
    }

    /// Returns whether the ingestion state machine allows a move to `next`.
    ///
    /// Moving from `Ready` to `Processing` requires an explicit reprocess action.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        match self {
            Self::MetadataOnly | Self::Failed | Self::Ready => matches!(next, Self::Processing),
            Self::Processing => matches!(next, Self::Ready | Self::Failed),
        }
    }
}

text_enum! {
    /// The origin of a paper's bibliographic metadata.
    pub enum MetadataSource {
        /// A scholarly record looked up by identifier.
        Identifier => "identifier",
        /// Metadata extracted from the PDF.
        Pdf => "pdf",
        /// Metadata inferred by a language model.
        Llm => "llm",
        /// Metadata entered or corrected by the user.
        User => "user",
    }
}

text_enum! {
    /// A stage of the paper ingestion pipeline.
    pub enum JobStage {
        /// Extract text from the PDF.
        Extract => "extract",
        /// Resolve bibliographic metadata.
        Metadata => "metadata",
        /// Split extracted text into passages.
        Chunk => "chunk",
        /// Generate embeddings for passages.
        Embed => "embed",
        /// Collect and match bibliographic references.
        References => "references",
        /// Compute connections to other papers.
        Connect => "connect",
    }
}

text_enum! {
    /// The execution status of an ingestion job.
    pub enum JobStatus {
        /// The job is waiting to run.
        Queued => "queued",
        /// The job is running.
        Running => "running",
        /// The job finished successfully.
        Done => "done",
        /// The job failed or was interrupted.
        Failed => "failed",
    }
}

text_enum! {
    /// The relationship represented by a connection between papers.
    pub enum ConnectionKind {
        /// One paper cites the other.
        Cites => "cites",
        /// Both papers cite one or more works identified in their bibliographies.
        SharedReferences => "shared_references",
        /// The papers have similar content.
        Similar => "similar",
        /// The user defined the relationship.
        Manual => "manual",
    }
}

text_enum! {
    /// How a paper connection was created.
    pub enum ConnectionOrigin {
        /// The application computed the connection.
        Auto => "auto",
        /// The user added the connection.
        Manual => "manual",
    }
}

text_enum! {
    /// A user override for an automatic connection.
    pub enum ConnectionOverrideAction {
        /// Hide the connection from view.
        Hidden => "hidden",
        /// Remove the connection and suppress it on recomputation.
        Removed => "removed",
    }
}

text_enum! {
    /// The author role of a conversation message.
    pub enum MessageRole {
        /// The user wrote the message.
        User => "user",
        /// The assistant generated the message.
        Assistant => "assistant",
    }
}

text_enum! {
    /// The result recorded for an assistant message.
    pub enum Outcome {
        /// The assistant produced an answer.
        Answered => "answered",
        /// The available sources could not answer the question.
        NotFound => "not_found",
        /// Answering failed.
        Error => "error",
        /// The spending limit prevented answering.
        RefusedBudget => "refused_budget",
    }
}

text_enum! {
    /// An individual citation validation flag on an assistant answer.
    pub enum AnswerFlag {
        /// A reviewed subset of the question could be answered with citations.
        PartialAnswer => "partial_answer",
        /// Citation markers that did not match retrieved sources were removed.
        InvalidCitationsRemoved => "invalid_citations_removed",
        /// At least one paragraph has no valid citation.
        HasUncitedParagraphs => "has_uncited_paragraphs",
    }
}

text_enum! {
    /// The content type of a notebook note.
    pub enum NoteKind {
        /// An answer saved from a conversation.
        Answer => "answer",
        /// A paper summary.
        Summary => "summary",
        /// A structured comparison of papers.
        Comparison => "comparison",
        /// An overview of papers in a topic.
        Overview => "overview",
        /// A note written by the user.
        Freeform => "freeform",
    }
}

text_enum! {
    /// The operation associated with a model usage record.
    pub enum UsageOperation {
        /// Generate an answer.
        Answer => "answer",
        /// Summarize, compare, or review papers.
        Analysis => "analysis",
        /// Generate embeddings.
        Embed => "embed",
        /// Infer bibliographic metadata.
        Metadata => "metadata",
        /// Describe a connection between papers.
        LinkDescription => "link_description",
    }
}

text_enum! {
    /// How a reference was matched to a paper in the workspace.
    pub enum ReferenceMatchMethod {
        /// Match by DOI.
        Doi => "doi",
        /// Match by arXiv identifier.
        Arxiv => "arxiv",
        /// Match by OpenAlex identifier.
        Openalex => "openalex",
        /// Match by title.
        Title => "title",
        /// No unambiguous match was found.
        None => "none",
    }
}

text_enum! {
    /// Where a bibliographic reference came from.
    pub enum ReferenceSource {
        /// The reference was retrieved from OpenAlex.
        Openalex => "openalex",
        /// The reference was parsed from the paper.
        Parsed => "parsed",
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Debug;

    use serde::de::DeserializeOwned;

    use super::*;
    use PaperStatus::{Failed, MetadataOnly, Processing, Ready};

    #[test]
    fn attaching_pdf_moves_metadata_only_paper_to_processing() {
        assert!(MetadataOnly.can_transition_to(Processing));
    }

    #[test]
    fn completing_ingestion_moves_processing_paper_to_ready() {
        assert!(Processing.can_transition_to(Ready));
    }

    #[test]
    fn failing_ingestion_moves_processing_paper_to_failed() {
        assert!(Processing.can_transition_to(Failed));
    }

    #[test]
    fn retrying_moves_failed_paper_to_processing() {
        assert!(Failed.can_transition_to(Processing));
    }

    #[test]
    fn reprocessing_moves_ready_paper_to_processing() {
        assert!(Ready.can_transition_to(Processing));
    }

    #[test]
    fn only_the_five_documented_transitions_are_allowed() {
        let allowed = [
            (MetadataOnly, Processing),
            (Processing, Ready),
            (Processing, Failed),
            (Failed, Processing),
            (Ready, Processing),
        ];

        for current in PaperStatus::ALL {
            for next in PaperStatus::ALL {
                assert_eq!(
                    current.can_transition_to(next),
                    allowed.contains(&(current, next)),
                    "transition from {current:?} to {next:?}"
                );
            }
        }
    }

    #[test]
    fn only_metadata_only_and_processing_are_valid_initial_statuses() {
        for status in PaperStatus::ALL {
            assert_eq!(
                status.is_valid_initial(),
                [MetadataOnly, Processing].contains(&status),
                "initial status {status:?}"
            );
        }
    }

    fn assert_enum_text_round_trips<T, const N: usize>(
        variants: [T; N],
        as_str: fn(&T) -> &'static str,
    ) -> serde_json::Result<()>
    where
        T: Debug + PartialEq + FromStr<Err = ParseEnumError> + Serialize + DeserializeOwned,
    {
        for variant in variants {
            let text = as_str(&variant);
            let json = serde_json::to_string(text)?;
            assert_eq!(serde_json::to_string(&variant)?, json, "{variant:?}");
            assert_eq!(serde_json::from_str::<T>(&json)?, variant, "{text}");
            assert_eq!(text.parse::<T>(), Ok(variant), "{text}");
        }
        Ok(())
    }

    #[test]
    fn all_variants_round_trip_through_text_and_json() -> serde_json::Result<()> {
        assert_enum_text_round_trips(PaperStatus::ALL, PaperStatus::as_str)?;
        assert_enum_text_round_trips(MetadataSource::ALL, MetadataSource::as_str)?;
        assert_enum_text_round_trips(JobStage::ALL, JobStage::as_str)?;
        assert_enum_text_round_trips(JobStatus::ALL, JobStatus::as_str)?;
        assert_enum_text_round_trips(ConnectionKind::ALL, ConnectionKind::as_str)?;
        assert_enum_text_round_trips(ConnectionOrigin::ALL, ConnectionOrigin::as_str)?;
        assert_enum_text_round_trips(
            ConnectionOverrideAction::ALL,
            ConnectionOverrideAction::as_str,
        )?;
        assert_enum_text_round_trips(MessageRole::ALL, MessageRole::as_str)?;
        assert_enum_text_round_trips(Outcome::ALL, Outcome::as_str)?;
        assert_enum_text_round_trips(AnswerFlag::ALL, AnswerFlag::as_str)?;
        assert_enum_text_round_trips(NoteKind::ALL, NoteKind::as_str)?;
        assert_enum_text_round_trips(UsageOperation::ALL, UsageOperation::as_str)?;
        assert_enum_text_round_trips(ReferenceMatchMethod::ALL, ReferenceMatchMethod::as_str)?;
        assert_enum_text_round_trips(ReferenceSource::ALL, ReferenceSource::as_str)
    }

    #[test]
    fn unknown_text_returns_an_error_naming_the_type_and_value() {
        let error = "Ready".parse::<PaperStatus>().expect_err("case matters");

        assert_eq!(error.to_string(), r#"invalid PaperStatus value "Ready""#);
    }
}
