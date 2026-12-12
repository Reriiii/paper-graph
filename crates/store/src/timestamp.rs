//! The single text format for every timestamp column (`created_at`, `updated_at`, `at`, …).
//!
//! Fixed-width UTC RFC 3339 with nanoseconds (`2026-12-13T08:30:00.000000000Z`), so text
//! order equals time order and range queries on indexed columns stay correct. Every
//! repository must store timestamps through [`encode`] and read them through [`decode`].

use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use crate::db::StoreError;

/// Encodes a timestamp for storage.
///
/// # Errors
///
/// Returns [`StoreError::Corrupt`] if the instant is outside the four-digit UTC year range.
pub fn encode(at: OffsetDateTime) -> Result<String, StoreError> {
    let utc = at.checked_to_utc().ok_or_else(|| StoreError::Corrupt {
        what: "timestamp is outside the representable UTC range".to_owned(),
    })?;
    if !(0..=9999).contains(&utc.year()) {
        return Err(StoreError::Corrupt {
            what: "timestamp requires a four-digit UTC year".to_owned(),
        });
    }
    let (hour, minute, second, nanosecond) = utc.as_hms_nano();
    Ok(format!(
        "{}T{hour:02}:{minute:02}:{second:02}.{nanosecond:09}Z",
        utc.date()
    ))
}

/// Decodes a stored timestamp.
///
/// # Errors
///
/// Returns [`StoreError::Corrupt`] if the stored text is not RFC 3339.
pub fn decode(text: &str) -> Result<OffsetDateTime, StoreError> {
    OffsetDateTime::parse(text, &Rfc3339).map_err(|_| StoreError::Corrupt {
        what: "stored timestamp is not RFC 3339".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use time::{Duration, format_description::well_known::Rfc3339};

    use super::*;

    fn at(text: &str) -> OffsetDateTime {
        OffsetDateTime::parse(text, &Rfc3339).unwrap_or(OffsetDateTime::UNIX_EPOCH)
    }

    #[test]
    fn round_trips_and_sorts_as_text() -> Result<(), StoreError> {
        let early = at("2026-12-13T08:30:00.5+02:00");
        let late = early + Duration::nanoseconds(1);
        let (a, b) = (encode(early)?, encode(late)?);
        assert_eq!(a, "2026-12-13T06:30:00.500000000Z");
        assert!(a < b);
        assert_eq!(decode(&a)?, early);
        Ok(())
    }

    #[test]
    fn rejects_bad_input() {
        // Year 0000 at +01:00 is year -1 in UTC, outside the four-digit range.
        assert!(encode(at("0000-01-01T00:30:00+01:00")).is_err());
        assert!(decode("yesterday").is_err());
    }
}
