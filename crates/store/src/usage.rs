//! Records model usage and reports spending over UTC time ranges.

use std::collections::{BTreeMap, btree_map::Entry};

use domain::{
    dto::{OperationUsage, TopicUsage},
    enums::UsageOperation,
    ids::TopicId,
    values::TopicName,
};
use rusqlite::{Connection, params};
use time::{OffsetDateTime, SignedDuration, UtcDateTime};

use crate::db::{Db, StoreError};

/// One model call and its cost as estimated at the time of the call.
#[derive(Debug, Clone)]
pub struct NewUsageRecord {
    /// When the call was made.
    pub at: OffsetDateTime,
    /// The operation that incurred usage.
    pub operation: UsageOperation,
    /// The topic to charge, if the call is attributed to one.
    pub topic_id: Option<TopicId>,
    /// The model that handled the call.
    pub model: String,
    /// The number of input tokens reported for the call.
    pub input_tokens: u64,
    /// The number of output tokens reported for the call.
    pub output_tokens: u64,
    /// The cost in USD, calculated from the configured prices at call time.
    pub estimated_cost_usd: f64,
}

/// Reads and writes model usage through a shared database handle.
#[derive(Debug, Clone)]
pub struct UsageRepo {
    db: Db,
}

impl UsageRepo {
    /// Creates a usage repository for the given database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Inserts a usage record and returns its SQLite ID.
    ///
    /// # Errors
    ///
    /// Returns an error if the cost is negative or non-finite, a token count or
    /// timestamp cannot be stored, or SQLite rejects the insert.
    pub async fn insert(&self, record: NewUsageRecord) -> Result<i64, StoreError> {
        let cost = valid_cost(record.estimated_cost_usd)?;
        let input_tokens = i64::try_from(record.input_tokens).map_err(|_| StoreError::Corrupt {
            what: "input token count exceeds the SQLite integer range".to_owned(),
        })?;
        let output_tokens =
            i64::try_from(record.output_tokens).map_err(|_| StoreError::Corrupt {
                what: "output token count exceeds the SQLite integer range".to_owned(),
            })?;
        let at = timestamp(record.at)?;

        self.db
            .call(move |db| {
                let mut statement = db.prepare(
                    "INSERT INTO usage_record
                        (at, operation, topic_id, model, input_tokens, output_tokens, estimated_cost_usd)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )?;
                Ok(statement.insert(params![
                    at,
                    record.operation.as_str(),
                    record.topic_id.map(TopicId::get),
                    record.model,
                    input_tokens,
                    output_tokens,
                    cost,
                ])?)
            })
            .await
    }

    /// Returns the total estimated cost in `[month_start, month_end)`, or zero for an empty range.
    ///
    /// # Errors
    ///
    /// Returns an error if a bound cannot be represented, the database read fails,
    /// or the total is negative or non-finite.
    pub async fn month_total_usd(
        &self,
        month_start: OffsetDateTime,
        month_end: OffsetDateTime,
    ) -> Result<f64, StoreError> {
        let (start, end) = (timestamp(month_start)?, timestamp(month_end)?);
        self.db
            .call(move |db| range_total_usd(db, &start, &end))
            .await
    }

    /// Returns usage by topic, usage by operation, and total estimated cost for `[start, end)`.
    ///
    /// Unattributed usage includes records whose topic has been deleted. Groups are ordered
    /// by topic ID (unattributed first) and by operation's stored name, respectively.
    ///
    /// # Errors
    ///
    /// Returns an error if a bound cannot be represented, a stored value is invalid,
    /// an aggregate exceeds its numeric range, or the database read fails.
    pub async fn month_summary(
        &self,
        start: OffsetDateTime,
        end: OffsetDateTime,
    ) -> Result<(Vec<TopicUsage>, Vec<OperationUsage>, f64), StoreError> {
        let (start, end) = (timestamp(start)?, timestamp(end)?);
        self.db
            .call(move |db| {
                let transaction = db.transaction()?;
                let total_usd = range_total_usd(&transaction, &start, &end)?;
                let (by_topic, by_operation) = group_usage(&transaction, &start, &end)?;
                transaction.commit()?;
                Ok((by_topic, by_operation, total_usd))
            })
            .await
    }
}

/// Returns the inclusive start and exclusive end of the UTC calendar month containing `now`.
/// Bounds beyond the date-time type's representable range are clamped to its limits.
#[must_use]
pub fn month_bounds(now: OffsetDateTime) -> (OffsetDateTime, OffsetDateTime) {
    let utc = now.checked_to_utc().unwrap_or_else(|| {
        if now.year() < 0 {
            UtcDateTime::MIN
        } else {
            UtcDateTime::MAX
        }
    });
    let start = utc
        .date()
        .saturating_sub(SignedDuration::days(i64::from(utc.day()) - 1))
        .midnight()
        .assume_utc();
    let days_in_month = i64::from(utc.month().length(utc.year()));
    (
        start,
        start.saturating_add(SignedDuration::days(days_in_month)),
    )
}

fn timestamp(at: OffsetDateTime) -> Result<String, StoreError> {
    let utc = at.checked_to_utc().ok_or_else(|| StoreError::Corrupt {
        what: "usage timestamp is outside the representable UTC range".to_owned(),
    })?;
    if !(0..=9999).contains(&utc.year()) {
        return Err(StoreError::Corrupt {
            what: "usage timestamp requires a four-digit UTC year".to_owned(),
        });
    }

    // Fixed-width RFC 3339 preserves nanosecond precision and SQLite text index ordering.
    let (hour, minute, second, nanosecond) = utc.as_hms_nano();
    Ok(format!(
        "{}T{hour:02}:{minute:02}:{second:02}.{nanosecond:09}Z",
        utc.date()
    ))
}

fn valid_cost(cost: f64) -> Result<f64, StoreError> {
    if cost.is_finite() && cost >= 0.0 {
        Ok(cost)
    } else {
        Err(StoreError::Corrupt {
            what: "estimated USD cost must be finite and non-negative".to_owned(),
        })
    }
}

fn token_count(value: i64) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Corrupt {
        what: "stored usage token count is negative".to_owned(),
    })
}

fn range_total_usd(db: &Connection, start: &str, end: &str) -> Result<f64, StoreError> {
    valid_cost(db.query_row(
        "SELECT TOTAL(estimated_cost_usd) FROM usage_record WHERE at >= ?1 AND at < ?2",
        [start, end],
        |row| row.get(0),
    )?)
}

#[derive(Default)]
struct Totals {
    input_tokens: u64,
    output_tokens: u64,
    usd: f64,
}

impl Totals {
    fn add(&mut self, usage: &Self) -> Result<(), StoreError> {
        let token_overflow = || StoreError::Corrupt {
            what: "monthly usage token total exceeds the u64 range".to_owned(),
        };
        self.input_tokens = self
            .input_tokens
            .checked_add(usage.input_tokens)
            .ok_or_else(token_overflow)?;
        self.output_tokens = self
            .output_tokens
            .checked_add(usage.output_tokens)
            .ok_or_else(token_overflow)?;
        self.usd = valid_cost(self.usd + usage.usd)?;
        Ok(())
    }
}

fn group_usage(
    db: &Connection,
    start: &str,
    end: &str,
) -> Result<(Vec<TopicUsage>, Vec<OperationUsage>), StoreError> {
    let mut statement = db.prepare(
        "SELECT topic.id, topic.name, usage_record.operation, usage_record.input_tokens,
                usage_record.output_tokens, usage_record.estimated_cost_usd
         FROM usage_record LEFT JOIN topic ON topic.id = usage_record.topic_id
         WHERE usage_record.at >= ?1 AND usage_record.at < ?2",
    )?;
    let mut rows = statement.query([start, end])?;
    let mut topics = BTreeMap::new();
    let mut operations = BTreeMap::new();

    // SQLite SUM on integer columns can overflow i64 even when the DTO's u64 total fits.
    while let Some(row) = rows.next()? {
        let topic_id = row.get::<_, Option<i64>>(0)?.map(TopicId::new);
        let operation = row
            .get::<_, String>(2)?
            .parse::<UsageOperation>()
            .map_err(|error| StoreError::Corrupt {
                what: error.to_string(),
            })?;
        let usage = Totals {
            input_tokens: token_count(row.get(3)?)?,
            output_tokens: token_count(row.get(4)?)?,
            usd: valid_cost(row.get(5)?)?,
        };

        let (_, topic_total) = match topics.entry(topic_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let name: Option<String> = row.get(1)?;
                let name = name
                    .as_deref()
                    .map(TopicName::new)
                    .transpose()
                    .map_err(|error| StoreError::Corrupt {
                        what: error.to_string(),
                    })?;
                entry.insert((name, Totals::default()))
            }
        };
        topic_total.add(&usage)?;
        operations
            .entry(operation.as_str())
            .or_insert((operation, Totals::default()))
            .1
            .add(&usage)?;
    }

    let by_topic = topics
        .into_iter()
        .map(|(topic_id, (topic_name, totals))| TopicUsage {
            topic_id,
            topic_name,
            input_tokens: totals.input_tokens,
            output_tokens: totals.output_tokens,
            total_usd: totals.usd,
        })
        .collect();
    let by_operation = operations
        .into_values()
        .map(|(operation, totals)| OperationUsage {
            operation,
            input_tokens: totals.input_tokens,
            output_tokens: totals.output_tokens,
            total_usd: totals.usd,
        })
        .collect();
    Ok((by_topic, by_operation))
}

#[cfg(test)]
mod tests {
    use time::{UtcOffset, format_description::well_known::Rfc3339};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn instant(text: &str) -> OffsetDateTime {
        OffsetDateTime::parse(text, &Rfc3339).expect("test timestamp is valid RFC 3339")
    }

    fn december() -> (OffsetDateTime, OffsetDateTime) {
        (
            instant("2026-12-01T00:00:00Z"),
            instant("2027-01-01T00:00:00Z"),
        )
    }

    fn record(at: OffsetDateTime, estimated_cost_usd: f64) -> NewUsageRecord {
        NewUsageRecord {
            at,
            operation: UsageOperation::Answer,
            topic_id: None,
            model: "test-model".to_owned(),
            input_tokens: 10,
            output_tokens: 4,
            estimated_cost_usd,
        }
    }

    #[tokio::test]
    async fn insert_returns_id_and_persists_the_record_in_utc() -> TestResult {
        let db = Db::open_in_memory()?;
        let repo = UsageRepo::new(db.clone());
        let id = repo
            .insert(record(instant("2027-01-01T00:00:00.123456789+07:00"), 0.25))
            .await?;
        let stored: (String, String, Option<i64>, String, i64, i64, f64) = db.call(move |db| {
            Ok(db.query_row(
                "SELECT at, operation, topic_id, model, input_tokens, output_tokens, estimated_cost_usd
                 FROM usage_record WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            )?)
        }).await?;
        assert_eq!(
            stored,
            (
                "2026-12-31T17:00:00.123456789Z".to_owned(),
                "answer".to_owned(),
                None::<i64>,
                "test-model".to_owned(),
                10_i64,
                4_i64,
                0.25_f64,
            )
        );
        let (start, end) = december();
        assert_eq!(repo.month_total_usd(start, end).await?, 0.25);
        Ok(())
    }

    #[tokio::test]
    async fn month_queries_include_start_and_exclude_end_at_nanosecond_precision() -> TestResult {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let (start, end) = december();
        let tick = SignedDuration::nanoseconds(1);
        for (at, cost) in [
            (start - tick, 8.0),
            (start, 0.125),
            (start + tick, 0.25),
            (end - tick, 0.5),
            (end, 16.0),
            (end + tick, 32.0),
        ] {
            repo.insert(record(at, cost)).await?;
        }

        let start_at_offset = instant("2026-12-01T07:00:00+07:00");
        assert_eq!(repo.month_total_usd(start_at_offset, end).await?, 0.875);
        let (topics, operations, total) = repo.month_summary(start_at_offset, end).await?;
        assert_eq!(total, 0.875);
        assert_eq!(topics.first().map(|group| group.input_tokens), Some(30));
        assert_eq!(
            operations.first().map(|group| group.output_tokens),
            Some(12)
        );
        assert_eq!(repo.month_total_usd(start + tick, end - tick).await?, 0.25);
        Ok(())
    }

    #[tokio::test]
    async fn month_summary_groups_usage_by_topic_and_operation_after_topic_deletion() -> TestResult
    {
        let db = Db::open_in_memory()?;
        let repo = UsageRepo::new(db.clone());
        db.call(|db| {
            db.execute_batch(
                "INSERT INTO topic (id, name, name_key, created_at, updated_at) VALUES
                 (1, 'Physics', 'physics', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z'),
                 (2, 'Chemistry', 'chemistry', '2026-12-01T00:00:00Z', '2026-12-01T00:00:00Z')",
            )?;
            Ok(())
        })
        .await?;

        let (start, end) = december();
        let physics = Some(TopicId::new(1));
        for (topic_id, operation, cost) in [
            (physics, UsageOperation::Answer, 1.0),
            (physics, UsageOperation::Embed, 0.25),
            (Some(TopicId::new(2)), UsageOperation::Answer, 0.5),
            (None, UsageOperation::Embed, 0.125),
        ] {
            repo.insert(NewUsageRecord {
                topic_id,
                operation,
                ..record(start, cost)
            })
            .await?;
        }
        db.call(|db| {
            db.execute("DELETE FROM topic WHERE id = 2", [])?;
            Ok(())
        })
        .await?;

        let (topics, operations, total) = repo.month_summary(start, end).await?;
        assert_eq!(total, 1.875);
        assert_eq!(
            topics,
            [
                TopicUsage {
                    topic_id: None,
                    topic_name: None,
                    input_tokens: 20,
                    output_tokens: 8,
                    total_usd: 0.625,
                },
                TopicUsage {
                    topic_id: physics,
                    topic_name: Some(TopicName::new("Physics")?),
                    input_tokens: 20,
                    output_tokens: 8,
                    total_usd: 1.25,
                },
            ]
        );
        assert_eq!(
            operations,
            [
                OperationUsage {
                    operation: UsageOperation::Answer,
                    input_tokens: 20,
                    output_tokens: 8,
                    total_usd: 1.5,
                },
                OperationUsage {
                    operation: UsageOperation::Embed,
                    input_tokens: 20,
                    output_tokens: 8,
                    total_usd: 0.375,
                },
            ]
        );
        Ok(())
    }

    #[tokio::test]
    async fn empty_month_returns_zero_cost_and_no_groups() -> TestResult {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let (start, end) = december();
        assert_eq!(repo.month_total_usd(start, end).await?, 0.0);
        assert_eq!(repo.month_summary(start, end).await?, (vec![], vec![], 0.0));
        Ok(())
    }

    #[tokio::test]
    async fn insert_rejects_negative_and_non_finite_costs() -> TestResult {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let (start, end) = december();
        for cost in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                repo.insert(record(start, cost)).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        assert_eq!(repo.month_summary(start, end).await?, (vec![], vec![], 0.0));
        Ok(())
    }

    #[tokio::test]
    async fn insert_rejects_token_counts_above_sqlite_integer_max() -> TestResult {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let (start, _) = december();
        let too_many_tokens = u64::try_from(i64::MAX)? + 1;
        for (input_tokens, output_tokens) in [(too_many_tokens, 0), (0, too_many_tokens)] {
            let usage = NewUsageRecord {
                input_tokens,
                output_tokens,
                ..record(start, 0.0)
            };
            assert!(matches!(
                repo.insert(usage).await,
                Err(StoreError::Corrupt { .. })
            ));
        }
        Ok(())
    }

    #[tokio::test]
    async fn month_summary_uses_the_full_u64_range_for_token_totals() -> TestResult {
        let repo = UsageRepo::new(Db::open_in_memory()?);
        let (start, end) = december();
        let usage = NewUsageRecord {
            input_tokens: u64::try_from(i64::MAX)?,
            ..record(start, 0.0)
        };
        repo.insert(usage.clone()).await?;
        repo.insert(usage.clone()).await?;
        let (topics, operations, _) = repo.month_summary(start, end).await?;
        assert_eq!(
            topics.first().map(|group| group.input_tokens),
            Some(u64::MAX - 1)
        );
        assert_eq!(
            operations.first().map(|group| group.input_tokens),
            Some(u64::MAX - 1)
        );

        repo.insert(usage).await?;
        assert!(matches!(
            repo.month_summary(start, end).await,
            Err(StoreError::Corrupt { .. })
        ));
        Ok(())
    }

    #[test]
    fn month_bounds_use_utc_across_the_year_boundary() {
        let (start, end) = month_bounds(instant("2027-01-01T03:00:00+07:00"));
        assert_eq!((start, end), december());
        assert_eq!(start.offset(), UtcOffset::UTC);
        assert_eq!(end.offset(), UtcOffset::UTC);
        assert_eq!(
            month_bounds(instant("2026-12-31T20:00:00-04:00")),
            (end, instant("2027-02-01T00:00:00Z"))
        );
    }
}
