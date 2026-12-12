//! Signed 64-bit identifiers for domain entities.
//!
//! Each entity has its own ID type, so IDs for different entities cannot be mixed or compared.

use std::{fmt, num::ParseIntError, str::FromStr};

use serde::{Deserialize, Serialize};

macro_rules! define_ids {
    ($( $(#[$meta:meta])* $name:ident ),+ $(,)?) => {
        $(
            $(#[$meta])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
            #[serde(transparent)]
            pub struct $name(i64);

            impl $name {
                /// Creates an ID from its integer value.
                #[must_use]
                pub const fn new(value: i64) -> Self {
                    Self(value)
                }

                /// Returns the underlying integer value.
                #[must_use]
                pub const fn get(self) -> i64 {
                    self.0
                }
            }

            impl fmt::Display for $name {
                fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                    fmt::Display::fmt(&self.0, formatter)
                }
            }

            impl FromStr for $name {
                type Err = ParseIntError;

                /// Parses the ID from a signed decimal integer.
                ///
                /// # Errors
                ///
                /// Returns a [`ParseIntError`] for invalid decimal input or values outside the `i64` range.
                fn from_str(input: &str) -> Result<Self, Self::Err> {
                    input.parse().map(Self::new)
                }
            }

            impl From<$name> for i64 {
                fn from(id: $name) -> Self {
                    id.get()
                }
            }
        )+
    };
}

define_ids! {
    /// Identifies a topic.
    TopicId,
    /// Identifies a paper.
    PaperId,
    /// Identifies an author.
    AuthorId,
    /// Identifies a passage.
    PassageId,
    /// Identifies a reference.
    ReferenceId,
    /// Identifies a connection.
    ConnectionId,
    /// Identifies a conversation.
    ConversationId,
    /// Identifies a message.
    MessageId,
    /// Identifies a citation.
    CitationId,
    /// Identifies a note.
    NoteId,
    /// Identifies a job.
    JobId,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_and_from_str_round_trip() -> Result<(), ParseIntError> {
        for (value, decimal) in [
            (i64::MIN, "-9223372036854775808"),
            (0, "0"),
            (i64::MAX, "9223372036854775807"),
        ] {
            let id = PaperId::new(value);
            let formatted = id.to_string();

            assert_eq!(formatted, decimal);
            assert_eq!(formatted.parse::<PaperId>()?, id);
            assert_eq!(id.get(), value);
            assert_eq!(i64::from(id), value);
        }
        Ok(())
    }

    #[test]
    fn serde_uses_a_bare_json_integer() -> serde_json::Result<()> {
        let id = TopicId::new(i64::MAX);
        let json = serde_json::to_string(&id)?;

        assert_eq!(json, "9223372036854775807");
        assert_eq!(serde_json::from_str::<TopicId>(&json)?, id);
        Ok(())
    }

    #[test]
    fn from_str_rejects_invalid_and_out_of_range_values() {
        for input in ["", "paper-42", "0x2a", "42.0", "9223372036854775808"] {
            assert!(input.parse::<PaperId>().is_err(), "accepted {input:?}");
        }
    }
}
