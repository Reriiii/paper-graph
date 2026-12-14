//! User-facing errors shared by the server and browser.

use std::{borrow::Cow, fmt};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ids::PaperId, values::ValueError};

/// Persisted extraction error for a PDF that requires a password.
pub const ENCRYPTED_PDF_MESSAGE: &str = "The PDF is encrypted. Please upload an unlocked copy.";

/// The upload limit that a file exceeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitKind {
    /// The file is larger than the allowed size.
    FileSize,
    /// The paper has more pages than allowed.
    PageCount,
}

impl LimitKind {
    /// Returns the canonical text used in JSON.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::FileSize => "file_size",
            Self::PageCount => "page_count",
        }
    }
}

/// An application failure with a message suitable for display to the user.
///
/// The HTTP contract's `NotFound.entity` uses `Cow<'static, str>` in place of
/// `&'static str` so the browser can deserialize an owned name from `AnswerEvent::Failed`.
/// The `PaperId` in `Duplicate` is the shared [`crate::ids::PaperId`] newtype.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Error)]
pub enum AppError {
    /// A requested entity could not be found.
    #[error("The requested {entity} was not found.")]
    NotFound {
        /// The user-facing name of the kind of entity, such as "topic".
        entity: Cow<'static, str>,
    },
    /// The user can correct an invalid input field.
    #[error("{field}: {message}")]
    Validation {
        /// The name of the invalid field.
        field: String,
        /// A user-facing explanation of how to correct the input.
        message: String,
    },
    /// The paper is already in the library and can be reused.
    #[error("This paper is already in your library.")]
    Duplicate {
        /// The ID of the existing paper.
        existing: PaperId,
    },
    /// An uploaded file exceeds a size or page-count limit.
    #[error(fmt = display_limit_exceeded)]
    LimitExceeded {
        /// The kind of limit exceeded.
        what: LimitKind,
        /// The allowed maximum with its unit, such as "50 MB" or "500 pages".
        limit: String,
    },
    /// The monthly spending limit prevented a paid operation.
    #[error("The monthly spending limit of ${limit_usd} has been reached.")]
    BudgetExceeded {
        /// The configured monthly spending limit in US dollars.
        limit_usd: f64,
    },
    /// The language model could not be used.
    #[error("The language model is unavailable: {reason}")]
    ModelUnavailable {
        /// A user-facing reason, such as a missing API key.
        reason: String,
    },
    /// A scholarly data provider is temporarily unavailable.
    #[error("{source} is unavailable right now. Try again later.")]
    ScholarlyUnavailable {
        /// The provider's display name, such as "Crossref".
        // The raw identifier opts out of thiserror's automatic error chaining.
        r#source: String,
    },
    /// An unexpected failure whose details are recorded in the local log.
    #[error("Something went wrong. Incident {incident_id} is in the local log.")]
    Internal {
        /// The incident identifier used to look up the log entry.
        incident_id: String,
    },
}

impl AppError {
    /// Creates a missing-entity error with the given user-facing entity name.
    #[must_use]
    pub fn not_found(entity: impl Into<Cow<'static, str>>) -> Self {
        Self::NotFound {
            entity: entity.into(),
        }
    }

    /// Creates a validation error with a field name and a user-facing message.
    #[must_use]
    pub fn validation(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl From<ValueError> for AppError {
    fn from(error: ValueError) -> Self {
        let field = match error {
            ValueError::InvalidTopicName => "name",
            ValueError::TopicDescriptionTooLong => "description",
            ValueError::InvalidDoi => "doi",
            ValueError::InvalidArxivId => "arxiv_id",
            ValueError::InvalidPublicationYear { .. } => "year",
            ValueError::InvalidConnectionLabel => "label",
            ValueError::EmptyIdentifier
            | ValueError::IdentifierTooLong
            | ValueError::InvalidIdentifier => "identifier",
        };
        Self::validation(field, error.to_string())
    }
}

fn display_limit_exceeded(
    what: &LimitKind,
    limit: &str,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    match what {
        LimitKind::FileSize => write!(f, "The file exceeds the {limit} limit."),
        LimitKind::PageCount => write!(f, "The file exceeds the page limit of {limit}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_user_facing_text_and_round_trips() -> serde_json::Result<()> {
        let cases = [
            (
                AppError::not_found("topic"),
                "The requested topic was not found.",
                r#"{"NotFound":{"entity":"topic"}}"#,
            ),
            (
                AppError::validation("name", "Enter a topic name."),
                "name: Enter a topic name.",
                r#"{"Validation":{"field":"name","message":"Enter a topic name."}}"#,
            ),
            (
                AppError::Duplicate {
                    existing: PaperId::new(42),
                },
                "This paper is already in your library.",
                r#"{"Duplicate":{"existing":42}}"#,
            ),
            (
                AppError::LimitExceeded {
                    what: LimitKind::FileSize,
                    limit: "50 MB".into(),
                },
                "The file exceeds the 50 MB limit.",
                r#"{"LimitExceeded":{"what":"file_size","limit":"50 MB"}}"#,
            ),
            (
                AppError::LimitExceeded {
                    what: LimitKind::PageCount,
                    limit: "500 pages".into(),
                },
                "The file exceeds the page limit of 500 pages.",
                r#"{"LimitExceeded":{"what":"page_count","limit":"500 pages"}}"#,
            ),
            (
                AppError::BudgetExceeded { limit_usd: 12.5 },
                "The monthly spending limit of $12.5 has been reached.",
                r#"{"BudgetExceeded":{"limit_usd":12.5}}"#,
            ),
            (
                AppError::ModelUnavailable {
                    reason: "Set an API key in Settings.".into(),
                },
                "The language model is unavailable: Set an API key in Settings.",
                r#"{"ModelUnavailable":{"reason":"Set an API key in Settings."}}"#,
            ),
            (
                AppError::ScholarlyUnavailable {
                    source: "Crossref".into(),
                },
                "Crossref is unavailable right now. Try again later.",
                r#"{"ScholarlyUnavailable":{"source":"Crossref"}}"#,
            ),
            (
                AppError::Internal {
                    incident_id: "A7".into(),
                },
                "Something went wrong. Incident A7 is in the local log.",
                r#"{"Internal":{"incident_id":"A7"}}"#,
            ),
        ];

        for (error, message, expected_json) in cases {
            assert_eq!(error.to_string(), message);
            let json = serde_json::to_string(&error)?;
            assert_eq!(json, expected_json);
            assert_eq!(serde_json::from_str::<AppError>(&json)?, error);
        }
        Ok(())
    }

    #[test]
    fn scholarly_provider_name_is_not_an_error_source() {
        let error = AppError::ScholarlyUnavailable {
            source: "Crossref".into(),
        };

        assert!(std::error::Error::source(&error).is_none());
    }

    #[test]
    fn limit_kind_text_matches_json() -> serde_json::Result<()> {
        for (kind, text) in [
            (LimitKind::FileSize, "file_size"),
            (LimitKind::PageCount, "page_count"),
        ] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(serde_json::to_string(&kind)?, serde_json::to_string(text)?);
        }
        Ok(())
    }

    #[test]
    fn value_errors_preserve_the_message_and_identify_the_field() {
        let cases = [
            (ValueError::InvalidTopicName, "name"),
            (ValueError::TopicDescriptionTooLong, "description"),
            (ValueError::InvalidDoi, "doi"),
            (ValueError::InvalidArxivId, "arxiv_id"),
            (ValueError::InvalidPublicationYear { latest: 2027 }, "year"),
            (ValueError::InvalidConnectionLabel, "label"),
            (ValueError::EmptyIdentifier, "identifier"),
            (ValueError::IdentifierTooLong, "identifier"),
            (ValueError::InvalidIdentifier, "identifier"),
        ];

        for (error, field) in cases {
            let message = error.to_string();
            assert_eq!(
                AppError::from(error),
                AppError::Validation {
                    field: field.into(),
                    message,
                }
            );
        }
    }
}
