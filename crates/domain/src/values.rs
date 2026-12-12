//! Validated topic and paper fields, connection labels, and paper identifier parsing.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use serde::de::{self, DeserializeSeed};
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

const MAX_TOPIC_NAME_CHARS: usize = 120;
const MAX_TOPIC_DESCRIPTION_CHARS: usize = 2_000;
const MAX_CONNECTION_LABEL_CHARS: usize = 80;
const MAX_IDENTIFIER_CHARS: usize = 2_048;
const MIN_PUBLICATION_YEAR: i32 = 1900;
const ARXIV_DOI_PREFIX: &str = "10.48550/arxiv.";

/// An invalid field value or paper identifier.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ValueError {
    /// A topic name is blank or too long after trimming.
    #[error("topic name must contain 1 to {MAX_TOPIC_NAME_CHARS} characters after trimming")]
    InvalidTopicName,
    /// A topic description exceeds the length limit.
    #[error("topic description must contain at most {MAX_TOPIC_DESCRIPTION_CHARS} characters")]
    TopicDescriptionTooLong,
    /// A DOI is malformed.
    #[error("DOI must have the form 10.xxxx/suffix with no whitespace")]
    InvalidDoi,
    /// An arXiv identifier is malformed.
    #[error("arXiv ID must have the form 2401.01234 or hep-th/9901001")]
    InvalidArxivId,
    /// A publication year is outside the permitted range.
    #[error("publication year must be between {MIN_PUBLICATION_YEAR} and {latest}")]
    InvalidPublicationYear {
        /// The latest permitted publication year.
        latest: i32,
    },
    /// A connection label is blank or too long.
    #[error(
        "connection label must contain non-whitespace text and at most {MAX_CONNECTION_LABEL_CHARS} characters"
    )]
    InvalidConnectionLabel,
    /// A paper identifier is blank.
    #[error("paper identifier is required")]
    EmptyIdentifier,
    /// A paper identifier exceeds the length limit.
    #[error("paper identifier must contain at most {MAX_IDENTIFIER_CHARS} characters")]
    IdentifierTooLong,
    /// A paper identifier is neither a supported DOI nor an arXiv ID.
    #[error("paper identifier must be a DOI, an arXiv ID, or a supported resolver URL")]
    InvalidIdentifier,
}

/// A trimmed topic name with its original case preserved.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TopicName(String);

impl TopicName {
    /// Trims surrounding whitespace and validates the topic name.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::InvalidTopicName`] if the trimmed name is blank or too long.
    pub fn new(name: &str) -> Result<Self, ValueError> {
        let name = name.trim();
        if name.is_empty() || exceeds_char_limit(name, MAX_TOPIC_NAME_CHARS) {
            return Err(ValueError::InvalidTopicName);
        }
        Ok(Self(name.to_owned()))
    }

    /// Returns the trimmed name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the lowercase key for case-insensitive uniqueness checks.
    pub fn normalized_key(&self) -> String {
        self.0.to_lowercase()
    }
}

/// The text of an optional topic description when present.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TopicDescription(String);

impl TopicDescription {
    /// Validates the length and preserves the description text.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::TopicDescriptionTooLong`] for descriptions over 2,000 characters.
    pub fn new(description: &str) -> Result<Self, ValueError> {
        if exceeds_char_limit(description, MAX_TOPIC_DESCRIPTION_CHARS) {
            return Err(ValueError::TopicDescriptionTooLong);
        }
        Ok(Self(description.to_owned()))
    }

    /// Returns the description text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A lowercase DOI without a resolver URL or `doi:` prefix.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Doi(String);

impl Doi {
    /// Parses a bare DOI, a `doi:`-prefixed value, or a doi.org or dx.doi.org URL.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::EmptyIdentifier`] or [`ValueError::IdentifierTooLong`]
    /// for blank or oversized input, and [`ValueError::InvalidDoi`] for a malformed DOI.
    pub fn parse(input: &str) -> Result<Self, ValueError> {
        Self::parse_trimmed(checked_identifier(input)?)
    }

    /// Returns the normalized DOI.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn parse_trimmed(input: &str) -> Result<Self, ValueError> {
        let doi = match resolver_parts(input) {
            Some((host, path))
                if host.eq_ignore_ascii_case("doi.org")
                    || host.eq_ignore_ascii_case("dx.doi.org") =>
            {
                decode_resolver_path(path).ok_or(ValueError::InvalidDoi)?
            }
            _ => {
                Cow::Borrowed(strip_prefix_ascii_case(input, "doi:").map_or(input, str::trim_start))
            }
        };

        let (prefix, suffix) = doi.split_once('/').ok_or(ValueError::InvalidDoi)?;
        let registrant = prefix.strip_prefix("10.").ok_or(ValueError::InvalidDoi)?;
        if registrant.len() < 4
            || !is_ascii_digits(registrant)
            || suffix.is_empty()
            || suffix.chars().any(is_identifier_separator)
        {
            return Err(ValueError::InvalidDoi);
        }

        let normalized = doi.to_lowercase();
        if exceeds_char_limit(&normalized, MAX_IDENTIFIER_CHARS) {
            return Err(ValueError::IdentifierTooLong);
        }
        Ok(Self(normalized))
    }
}

/// A modern or legacy arXiv ID without its version.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ArxivId(String);

impl ArxivId {
    /// Parses a bare or prefixed arXiv ID, or an arxiv.org abstract or PDF URL.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::EmptyIdentifier`] or [`ValueError::IdentifierTooLong`]
    /// for blank or oversized input, and [`ValueError::InvalidArxivId`] for malformed IDs.
    pub fn parse(input: &str) -> Result<Self, ValueError> {
        Self::parse_trimmed(checked_identifier(input)?)
    }

    /// Returns the ID without its version.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn parse_trimmed(input: &str) -> Result<Self, ValueError> {
        let (raw, is_pdf) = match resolver_parts(input) {
            Some((host, path)) if host.eq_ignore_ascii_case("arxiv.org") => {
                let (kind, path) = path.split_once('/').ok_or(ValueError::InvalidArxivId)?;
                if !matches!(kind, "abs" | "pdf") {
                    return Err(ValueError::InvalidArxivId);
                }
                let id = decode_resolver_path(path).ok_or(ValueError::InvalidArxivId)?;
                (id, kind == "pdf")
            }
            _ => {
                let id = strip_prefix_ascii_case(input, "arxiv:").map_or(input, str::trim_start);
                (Cow::Borrowed(id), false)
            }
        };
        let id = if is_pdf {
            raw.strip_suffix(".pdf").unwrap_or(&raw)
        } else {
            &raw
        };
        Self::parse_bare(id)
    }

    fn parse_bare(id: &str) -> Result<Self, ValueError> {
        let (archive, number) = id
            .split_once('/')
            .map_or((None, id), |(archive, number)| (Some(archive), number));
        let number = match number.split_once(['v', 'V']) {
            Some((base, version))
                if is_ascii_digits(version) && version.bytes().any(|digit| digit != b'0') =>
            {
                base
            }
            Some(_) => return Err(ValueError::InvalidArxivId),
            None => number,
        };

        if let Some(archive) = archive {
            if number.len() != 7
                || !is_ascii_digits(number)
                || !number.get(..4).is_some_and(is_arxiv_date)
            {
                return Err(ValueError::InvalidArxivId);
            }
            let (name, class) = archive
                .split_once('.')
                .map_or((archive, None), |(name, class)| (name, Some(class)));
            if !name.split('-').all(is_ascii_letters)
                || class.is_some_and(|class| class.len() != 2 || !is_ascii_letters(class))
            {
                return Err(ValueError::InvalidArxivId);
            }
            let mut normalized = name.to_ascii_lowercase();
            if let Some(class) = class {
                normalized.push('.');
                normalized.push_str(&class.to_ascii_uppercase());
            }
            normalized.push('/');
            normalized.push_str(number);
            return Ok(Self(normalized));
        }

        let (date, sequence) = number.split_once('.').ok_or(ValueError::InvalidArxivId)?;
        if !is_arxiv_date(date) || !matches!(sequence.len(), 4 | 5) || !is_ascii_digits(sequence) {
            return Err(ValueError::InvalidArxivId);
        }
        Ok(Self(number.to_owned()))
    }
}

/// A publication year validated against a caller-supplied current year.
///
/// Serializes as an integer. Use [`Self::deserialize_seed`] to validate that integer
/// against the current year during deserialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct PublicationYear(i32);

impl PublicationYear {
    /// Validates a year from 1900 up to and including the year after the supplied current year.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::InvalidPublicationYear`] if the year is outside that range.
    pub fn new(year: i32, current_year: i32) -> Result<Self, ValueError> {
        let latest = current_year.saturating_add(1);
        if !(MIN_PUBLICATION_YEAR..=latest).contains(&year) {
            return Err(ValueError::InvalidPublicationYear { latest });
        }
        Ok(Self(year))
    }

    /// Returns the publication year as an integer.
    pub fn get(self) -> i32 {
        self.0
    }

    /// Returns a Serde seed that uses the caller's current year when validating input.
    pub fn deserialize_seed(current_year: i32) -> PublicationYearSeed {
        PublicationYearSeed(current_year)
    }
}

impl fmt::Display for PublicationYear {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

/// Deserializes an integer publication year using the current year supplied by the caller.
#[derive(Debug, Clone, Copy)]
pub struct PublicationYearSeed(i32);

impl<'de> DeserializeSeed<'de> for PublicationYearSeed {
    type Value = PublicationYear;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        let year = i32::deserialize(deserializer)?;
        PublicationYear::new(year, self.0).map_err(de::Error::custom)
    }
}

/// A nonblank connection label of at most 80 characters.
///
/// Automatic connections supply their fixed label when they construct the value.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConnectionLabel(String);

impl ConnectionLabel {
    /// Validates a label and preserves its text.
    ///
    /// # Errors
    ///
    /// Returns [`ValueError::InvalidConnectionLabel`] if the label is blank or too long.
    pub fn new(label: &str) -> Result<Self, ValueError> {
        if exceeds_char_limit(label, MAX_CONNECTION_LABEL_CHARS) || label.trim().is_empty() {
            return Err(ValueError::InvalidConnectionLabel);
        }
        Ok(Self(label.to_owned()))
    }

    /// Returns the connection label.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// Keep string conversion and Serde validation routed through each type's constructor.
macro_rules! impl_string_value {
    ($type:ident, $constructor:ident) => {
        impl FromStr for $type {
            type Err = ValueError;

            fn from_str(input: &str) -> Result<Self, Self::Err> {
                Self::$constructor(input)
            }
        }

        impl TryFrom<String> for $type {
            type Error = ValueError;

            fn try_from(input: String) -> Result<Self, Self::Error> {
                input.parse()
            }
        }

        impl From<$type> for String {
            fn from(value: $type) -> Self {
                value.0
            }
        }

        impl fmt::Display for $type {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(self.as_str())
            }
        }
    };
}

impl_string_value!(TopicName, new);
impl_string_value!(TopicDescription, new);
impl_string_value!(Doi, parse);
impl_string_value!(ArxivId, parse);
impl_string_value!(ConnectionLabel, new);

/// A normalized identifier for a paper.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Identifier {
    /// A digital object identifier.
    Doi(Doi),
    /// An arXiv ID, including one extracted from an arXiv DOI.
    Arxiv(ArxivId),
}

/// Parses a DOI or arXiv ID from text or a supported resolver URL.
///
/// DOIs in the arXiv DOI namespace are returned as [`Identifier::Arxiv`].
///
/// # Errors
///
/// Returns [`ValueError::EmptyIdentifier`] or [`ValueError::IdentifierTooLong`] for blank or
/// oversized input, [`ValueError::InvalidArxivId`] for malformed arXiv DOI suffixes, and
/// [`ValueError::InvalidIdentifier`] for other unrecognized input.
pub fn parse_identifier(input: &str) -> Result<Identifier, ValueError> {
    let input = checked_identifier(input)?;
    match Doi::parse_trimmed(input) {
        Ok(doi) => match doi.as_str().strip_prefix(ARXIV_DOI_PREFIX) {
            Some(id) => ArxivId::parse_bare(id).map(Identifier::Arxiv),
            None => Ok(Identifier::Doi(doi)),
        },
        Err(ValueError::InvalidDoi) => ArxivId::parse_trimmed(input)
            .map(Identifier::Arxiv)
            .map_err(|_| ValueError::InvalidIdentifier),
        Err(error) => Err(error),
    }
}

fn exceeds_char_limit(value: &str, limit: usize) -> bool {
    value.chars().nth(limit).is_some()
}

fn checked_identifier(input: &str) -> Result<&str, ValueError> {
    if exceeds_char_limit(input, MAX_IDENTIFIER_CHARS) {
        return Err(ValueError::IdentifierTooLong);
    }
    let input = input.trim();
    if input.is_empty() {
        return Err(ValueError::EmptyIdentifier);
    }
    Ok(input)
}

fn is_ascii_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_ascii_letters(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_alphabetic())
}

fn is_arxiv_date(date: &str) -> bool {
    date.len() == 4
        && is_ascii_digits(date)
        && matches!(
            date.get(2..).and_then(|month| month.parse().ok()),
            Some(1_u8..=12)
        )
}

fn strip_prefix_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    let (start, rest) = value.split_at_checked(prefix.len())?;
    start.eq_ignore_ascii_case(prefix).then_some(rest)
}

fn is_identifier_separator(character: char) -> bool {
    character.is_whitespace() || character.is_control()
}

fn resolver_parts(input: &str) -> Option<(&str, &str)> {
    let input = strip_prefix_ascii_case(input, "https://")
        .or_else(|| strip_prefix_ascii_case(input, "http://"))
        .unwrap_or(input);
    let (host, path) = input.split_once('/')?;
    let path = path.split_once(['?', '#']).map_or(path, |(path, _)| path);
    Some((host, path))
}

fn decode_resolver_path(path: &str) -> Option<Cow<'_, str>> {
    if !path.contains('%') {
        return Some(Cow::Borrowed(path));
    }

    let mut bytes = path.bytes();
    let mut decoded = Vec::with_capacity(path.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            decoded.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            decoded.push(byte);
        }
    }
    String::from_utf8(decoded).ok().map(Cow::Owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn topic_names_trim_and_count_unicode_characters() {
        let raw = "É".repeat(120);
        let name = TopicName::new(&format!(" \u{2003}{raw}\n")).expect("valid topic name");
        assert_eq!(name.as_str(), raw);
        assert_eq!(name.normalized_key(), "é".repeat(120));
        assert!(TopicName::new("界").is_ok());
        assert_eq!(
            TopicName::new(" \u{2003}"),
            Err(ValueError::InvalidTopicName)
        );
        assert_eq!(
            TopicName::new(&"界".repeat(121)),
            Err(ValueError::InvalidTopicName)
        );
    }

    #[test]
    fn descriptions_preserve_text_and_are_bounded() {
        let raw = format!(" {}\n", "界".repeat(1_998));
        let description = TopicDescription::new(&raw).expect("valid topic description");
        assert_eq!(description.as_str(), raw);
        assert_eq!(description.to_string(), raw);
        assert!(TopicDescription::new("").is_ok());
        assert_eq!(
            TopicDescription::new(&"界".repeat(2_001)),
            Err(ValueError::TopicDescriptionTooLong)
        );
    }

    #[test]
    fn labels_require_text_and_count_unicode_characters() {
        let raw = format!(" {} ", "界".repeat(78));
        let label = ConnectionLabel::new(&raw).expect("valid connection label");
        assert_eq!(label.as_str(), raw);
        assert_eq!(label.to_string(), raw);
        for invalid in ["", "\t \u{2003}", &"界".repeat(81)] {
            assert_eq!(
                ConnectionLabel::new(invalid),
                Err(ValueError::InvalidConnectionLabel)
            );
        }
    }

    #[test]
    fn years_use_inclusive_caller_supplied_bounds() {
        for year in [1900, 2027] {
            let value = PublicationYear::new(year, 2026).expect("valid publication year");
            assert_eq!(value.get(), year);
            assert_eq!(value.to_string(), year.to_string());
        }
        for year in [1899, 2028] {
            assert_eq!(
                PublicationYear::new(year, 2026),
                Err(ValueError::InvalidPublicationYear { latest: 2027 })
            );
        }
        assert!(PublicationYear::new(i32::MAX, i32::MAX).is_ok());
        assert!(PublicationYear::new(1900, i32::MIN).is_err());
    }

    #[test]
    fn dois_normalize_bare_prefixed_and_resolver_forms() {
        for (input, expected) in [
            (" 10.1000/AbC ", "10.1000/abc"),
            ("DOI: 10.1000/AbC", "10.1000/abc"),
            ("https://doi.org/10.1000/AbC", "10.1000/abc"),
            ("http://dx.doi.org/10.1000/AbC", "10.1000/abc"),
            (
                "HTTPS://DOI.ORG/10.1000/A%2Fb%3Fc?ref=home#link",
                "10.1000/a/b?c",
            ),
            ("10.12345/ÉTUDE#1", "10.12345/étude#1"),
        ] {
            assert_eq!(Doi::parse(input).expect(input).as_str(), expected);
        }
    }

    #[test]
    fn dois_reject_bad_prefixes_suffixes_and_resolvers() {
        for input in [
            "11.1000/abc",
            "10.a000/abc",
            "10./abc",
            "10.1000",
            "10.1000/",
            "10.1000/a b",
            "10.1000/a\u{2003}b",
            "10.1000/a\0b",
            "https://doi.org/10.1000/a%20b",
            "https://doi.org/10.1000/a%2",
            "https://doi.org/10.1000/a%FF",
            "https://doi.org.example/10.1000/abc",
            "https://doi.org@other.example/10.1000/abc",
            "ftp://doi.org/10.1000/abc",
        ] {
            assert_eq!(Doi::parse(input), Err(ValueError::InvalidDoi), "{input}");
        }
    }

    #[test]
    fn arxiv_ids_normalize_modern_legacy_prefixed_and_resolver_forms() {
        for (input, expected) in [
            (" 2401.01234 ", "2401.01234"),
            ("0704.0001v2", "0704.0001"),
            ("hep-th/9901001v2", "hep-th/9901001"),
            ("arXiv: math.GT/0309136v1", "math.GT/0309136"),
            ("https://ARXIV.ORG/abs/2401.01234v3", "2401.01234"),
            ("arxiv.org/abs/hep-th/9901001v2", "hep-th/9901001"),
            ("https://arxiv.org/pdf/2401.01234", "2401.01234"),
            ("http://arxiv.org/pdf/2401.01234v3.pdf", "2401.01234"),
            (
                "https://arxiv.org/pdf/math.GT/0309136v1.pdf?download=1#page=2",
                "math.GT/0309136",
            ),
        ] {
            assert_eq!(ArxivId::parse(input).expect(input).as_str(), expected);
        }
    }

    #[test]
    fn arxiv_ids_reject_bad_numbers_versions_and_resolvers() {
        for input in [
            "2400.01234",
            "2413.01234",
            "2401.123",
            "2401.012345",
            "2401.１２３４",
            "2401.01234v",
            "2401.01234v0",
            "2401.01234v1v2",
            "2401.01234.pdf",
            "hep-th/9913001",
            "hep-th/990100",
            "math.GT.more/0309136",
            "math./0309136",
            "arxiv.org/html/2401.01234",
            "https://arxiv.org/abs/2401.01234.pdf",
            "https://arxiv.org.example/abs/2401.01234",
            "https://example.com/?url=https://arxiv.org/abs/2401.01234",
        ] {
            assert_eq!(
                ArxivId::parse(input),
                Err(ValueError::InvalidArxivId),
                "{input}"
            );
        }
    }

    #[test]
    fn identifier_parser_dispatches_and_recognizes_arxiv_dois() {
        let doi = Identifier::Doi(Doi::parse("10.1000/article").expect("valid DOI"));
        for input in ["10.1000/Article", "https://dx.doi.org/10.1000/Article"] {
            assert_eq!(parse_identifier(input).as_ref(), Ok(&doi));
        }
        let arxiv = Identifier::Arxiv(ArxivId::parse("2401.01234").expect("valid arXiv ID"));
        for input in [
            "2401.01234v2",
            "https://arxiv.org/abs/2401.01234",
            "https://arxiv.org/pdf/2401.01234v2.pdf",
            "10.48550/arXiv.2401.01234",
            "DOI:10.48550/ARXIV.2401.01234v2",
            "https://doi.org/10.48550/arXiv.2401.01234",
        ] {
            assert_eq!(parse_identifier(input).as_ref(), Ok(&arxiv));
        }
        assert_eq!(
            parse_identifier("10.48550/arXiv.math.GT/0309136v2"),
            ArxivId::parse("math.GT/0309136").map(Identifier::Arxiv)
        );
        assert_eq!(
            parse_identifier("10.48550/arXiv.invalid"),
            Err(ValueError::InvalidArxivId)
        );
        assert_eq!(
            parse_identifier("unknown identifier"),
            Err(ValueError::InvalidIdentifier)
        );
    }

    #[test]
    fn identifier_limits_apply_to_input_and_normalized_dois() {
        let at_limit = format!("10.1000/{}", "界".repeat(2_040));
        assert!(parse_identifier(&at_limit).is_ok());
        for input in [
            format!("{at_limit}界"),
            format!(" {at_limit}"),
            format!("10.1000/{}", "İ".repeat(2_040)),
        ] {
            assert_eq!(parse_identifier(&input), Err(ValueError::IdentifierTooLong));
        }
        assert_eq!(
            parse_identifier(" \u{2003}"),
            Err(ValueError::EmptyIdentifier)
        );
    }

    #[test]
    fn string_serde_normalizes_and_validates() -> Result<(), serde_json::Error> {
        fn canonical<T: Deserialize<'static> + Serialize>(
            input: &'static str,
            expected: &str,
        ) -> Result<(), serde_json::Error> {
            assert_eq!(
                serde_json::to_string(&serde_json::from_str::<T>(input)?)?,
                expected
            );
            Ok(())
        }

        canonical::<TopicName>(r#"" Test ""#, r#""Test""#)?;
        canonical::<TopicDescription>(r#"" Two lines\nof text ""#, r#"" Two lines\nof text ""#)?;
        canonical::<ConnectionLabel>(r#"" compares with ""#, r#"" compares with ""#)?;
        canonical::<Doi>(r#""DOI:10.1000/AbC""#, r#""10.1000/abc""#)?;
        canonical::<ArxivId>(r#""https://arxiv.org/abs/2401.01234v2""#, r#""2401.01234""#)?;

        let long_description = serde_json::to_string(&"界".repeat(2_001))?;
        assert!(serde_json::from_str::<TopicName>(r#"" ""#).is_err());
        assert!(serde_json::from_str::<TopicDescription>(&long_description).is_err());
        assert!(serde_json::from_str::<ConnectionLabel>(r#"" ""#).is_err());
        assert!(serde_json::from_str::<Doi>(r#""10.1000/""#).is_err());
        assert!(serde_json::from_str::<ArxivId>(r#""2401.01234v""#).is_err());
        Ok(())
    }

    #[test]
    fn publication_year_serde_validates_using_its_seed() -> Result<(), serde_json::Error> {
        let seed = PublicationYear::deserialize_seed(2026);
        let mut valid = serde_json::Deserializer::from_str("2027");
        let value = seed.deserialize(&mut valid)?;
        valid.end()?;
        assert_eq!(value.get(), 2027);
        assert_eq!(serde_json::to_string(&value)?, "2027");
        for invalid in ["1899", "2028", r#""2027""#] {
            let mut deserializer = serde_json::Deserializer::from_str(invalid);
            assert!(seed.deserialize(&mut deserializer).is_err());
        }
        Ok(())
    }

    proptest! {
        #[test]
        fn topic_names_round_trip(input in "[A-Za-zéΩ界][A-Za-zéΩ界0-9 ]{0,119}") {
            let name = TopicName::new(&format!("  {input}\n"))?;
            prop_assert_eq!(name.to_string().parse::<TopicName>()?, name);
        }

        #[test]
        fn dois_round_trip(registrant in "[0-9]{4,9}", suffix in "[A-Za-zéΩ界0-9./_()-]{1,60}") {
            let doi = Doi::parse(&format!("doi:10.{registrant}/{suffix}"))?;
            prop_assert_eq!(Doi::parse(&doi.to_string())?, doi);
        }

        #[test]
        fn arxiv_ids_round_trip(
            id in prop_oneof![
                "[0-9]{2}(0[1-9]|1[0-2])\\.[0-9]{4,5}",
                "[a-z]{2,8}(-[a-z]{2,8})?(\\.[A-Z]{2})?/[0-9]{2}(0[1-9]|1[0-2])[0-9]{3}",
            ],
            version in 1..=1000_u16,
        ) {
            let arxiv = ArxivId::parse(&format!("arXiv: {id}v{version}"))?;
            prop_assert_eq!(arxiv.as_str(), id);
            prop_assert_eq!(ArxivId::parse(&arxiv.to_string())?, arxiv);
        }

        #[test]
        fn parsers_never_panic_on_arbitrary_input(
            input in prop::collection::vec(any::<char>(), 0..2_100),
            year in any::<i32>(),
            current_year in any::<i32>(),
        ) {
            let input: String = input.into_iter().collect();
            let _ = TopicName::new(&input);
            let _ = TopicDescription::new(&input);
            let _ = ConnectionLabel::new(&input);
            let _ = Doi::parse(&input);
            let _ = ArxivId::parse(&input);
            let _ = parse_identifier(&input);
            let _ = PublicationYear::new(year, current_year);
        }
    }
}
