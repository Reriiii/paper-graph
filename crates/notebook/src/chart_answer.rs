//! Answer a narrowly scoped maximum question from a fully recovered chart series.

use crate::{prompt::AnswerSources, validate::ValidatedAnswer};

fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn country_max_condition(question: &str) -> Option<String> {
    let question = question
        .trim()
        .trim_end_matches(['?', '.'])
        .to_ascii_lowercase();
    let (head, condition) = question.split_once(" for whom ")?;
    if !head.starts_with("which country ")
        || !head.contains(" highest percentage")
        || condition.split_whitespace().count() < 4
        || condition.len() > 120
    {
        return None;
    }
    Some(compact(condition))
}

fn matched_rows<'a>(text: &'a str, condition: &str) -> Option<&'a str> {
    let mut lines = text.lines();
    let title = compact(lines.next()?.strip_prefix("Chart: ")?);
    if !title.ends_with("bycountry") {
        return None;
    }
    let series = compact(lines.next()?.strip_prefix("Series: ")?);
    if !series.starts_with(condition) || condition.is_empty() {
        return None;
    }
    let rows = lines.next()?;
    lines.next().is_none().then_some(rows)
}

fn winner(rows: &str) -> Option<(String, u8)> {
    let mut rows = rows
        .split(" | ")
        .map(|entry| {
            let (label, value) = entry.split_once(": ")?;
            let value: u8 = value.strip_suffix('%')?.parse().ok()?;
            (value <= 100
                && (2..=42).contains(&label.len())
                && label
                    .chars()
                    .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-')))
            .then_some((label, value))
        })
        .collect::<Option<Vec<_>>>()?;
    if !(6..=24).contains(&rows.len()) {
        return None;
    }
    rows.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
    let [(label, value), (_, runner_up), ..] = rows.as_slice() else {
        return None;
    };
    // An aggregate maximum cannot establish the country maximum.
    if value == runner_up
        || ["all", "among", "gcc", "total"].iter().any(|word| {
            label
                .split_whitespace()
                .any(|part| part.eq_ignore_ascii_case(word))
        })
    {
        return None;
    }
    Some(((*label).to_owned(), *value))
}

impl AnswerSources<'_> {
    pub(crate) fn country_chart_max(
        &self,
        condition: &str,
    ) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        let mut candidates = self
            .passages
            .iter()
            .enumerate()
            .filter(|(_, passage)| passage.page_start == passage.page_end)
            .filter_map(|(index, passage)| {
                matched_rows(&passage.text, condition).map(|rows| (index + 1, rows))
            });
        let Some((marker, rows)) = candidates.next() else {
            return Ok(None);
        };
        if candidates.next().is_some() {
            return Ok(None);
        }
        let Some((label, value)) = winner(rows) else {
            return Ok(None);
        };
        self.validate(&format!("{label}, at {value}% [S{marker}]."))
            .map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_series_requires_exact_condition_and_unique_country_maximum() {
        let chart = "Chart: Values by country\nSeries: Local parks are important for our community\nDelta: 65% | Echo: 64% | Able: 41% | Beta: 39% | Charlie: 37% | Foxtrot: 2%";
        let condition = country_max_condition(
            "Which country had the highest percentage of respondents for whom local parks are important?",
        );
        assert_eq!(
            condition
                .as_deref()
                .and_then(|condition| matched_rows(chart, condition))
                .and_then(winner),
            Some(("Delta".into(), 65))
        );
        assert!(matched_rows(chart, "foreignparks").is_none());
        let tie = chart.replace("Echo: 64%", "Echo: 65%");
        assert!(
            condition
                .as_deref()
                .and_then(|condition| matched_rows(&tie, condition))
                .and_then(winner)
                .is_none()
        );
    }
}
