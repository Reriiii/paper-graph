//! Compute answers from labelled percentages in one recovered chart series.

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

fn percentage_rows(rows: &str) -> Option<Vec<(&str, u8)>> {
    rows.split(" | ")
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
        .collect()
}

fn aggregate(label: &str) -> bool {
    label.split_whitespace().any(|part| {
        ["all", "among", "gcc", "total"]
            .iter()
            .any(|word| part.eq_ignore_ascii_case(word))
    })
}

fn winner(rows: &str) -> Option<(String, u8)> {
    let mut rows = percentage_rows(rows)?;
    if !(6..=24).contains(&rows.len()) {
        return None;
    }
    rows.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
    let [(label, value), (_, runner_up), ..] = rows.as_slice() else {
        return None;
    };
    // An aggregate maximum cannot establish the country maximum.
    if value == runner_up || aggregate(label) {
        return None;
    }
    Some(((*label).to_owned(), *value))
}

pub(crate) fn chart_gap_question(question: &str) -> Option<([&str; 2], String)> {
    let question = question.trim().trim_end_matches('?');
    let (head, condition) = question.split_once(" for respondents for whom ")?;
    let (prefix, labels) = head.split_once(" between ")?;
    if ![
        "what is the percentage-point difference",
        "what is the percentage point difference",
    ]
    .iter()
    .any(|form| prefix.eq_ignore_ascii_case(form))
        || !(4..=20).contains(&condition.split_whitespace().count())
        || condition.len() > 120
    {
        return None;
    }
    let (first, second) = labels.split_once(" and ")?;
    if compact(first) == compact(second)
        || [first, second].into_iter().any(|label| {
            !(2..=42).contains(&label.len())
                || label.contains(" and ")
                || aggregate(label)
                || !label
                    .chars()
                    .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-'))
        })
    {
        return None;
    }
    Some(([first.trim(), second.trim()], compact(condition)))
}

fn chart_gap<'a>(rows: &'a [(&'a str, u8)], labels: [&str; 2]) -> Option<[(&'a str, u8); 2]> {
    let unique = |label: &str| {
        let mut matches = rows
            .iter()
            .copied()
            .filter(|(name, _)| name.eq_ignore_ascii_case(label));
        let row = matches.next()?;
        matches.next().is_none().then_some(row)
    };
    Some([unique(labels[0])?, unique(labels[1])?])
}

fn title_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| !ch.is_alphabetic())
        .filter(|word| word.len() >= 4)
}

fn response_label_question(question: &str) -> Option<(u8, String)> {
    let question = question.trim().trim_end_matches('?');
    if question.len() > 220 || question.contains(['?', ';']) {
        return None;
    }
    let question = question.to_lowercase();
    let question = if question.starts_with("according to ") {
        question.split_once(", ")?.1
    } else {
        &question
    };
    let value_and_subject = question
        .strip_prefix("how do ")
        .or_else(|| question.strip_prefix("what do "))?;
    let (percentage, subject) = value_and_subject.split_once(" of ")?;
    let percentage = percentage.strip_suffix('%')?.parse::<u8>().ok()?;
    (percentage <= 100 && title_words(subject).count() >= 4)
        .then_some((percentage, subject.to_owned()))
}

fn percent_label(line: &str) -> Option<(&str, u8)> {
    let (label, percent) = line.rsplit_once(' ')?;
    let percent = percent.strip_suffix('%')?.parse::<u8>().ok()?;
    (percent <= 100
        && (2..=60).contains(&label.len())
        && label
            .chars()
            .all(|ch| ch.is_alphabetic() || matches!(ch, ' ' | '-')))
    .then_some((label, percent))
}

struct ResponseLabel<'a> {
    label: &'a str,
    quote: &'a str,
    offset: usize,
}

fn chart_response_labels<'a>(
    source: &'a str,
    value: u8,
    subject: &str,
) -> Result<Vec<ResponseLabel<'a>>, ()> {
    let blocks = source
        .split("\n\n")
        .scan(0_usize, |offset, block| {
            let start = *offset;
            *offset += block.len() + 2;
            Some((start, block))
        })
        .collect::<Vec<_>>();
    let topic: std::collections::HashSet<_> = title_words(subject).collect();
    let mut results = Vec::new();
    for (index, &(offset, title)) in blocks.iter().enumerate() {
        if !title.contains('%') || title.len() > 250 {
            continue;
        }
        let lower = title.to_lowercase();
        let title: std::collections::HashSet<_> = title_words(&lower).collect();
        if title.intersection(&topic).count() < 4 {
            continue;
        }
        let rows = blocks
            .iter()
            .skip(index + 1)
            .map_while(|&(start, block)| {
                let (label, percent) = percent_label(block)?;
                Some((start + block.len(), label, percent))
            })
            .collect::<Vec<_>>();
        if rows.len() < 2 {
            continue;
        }
        let mut matching = rows.into_iter().filter(|(_, _, percent)| *percent == value);
        let Some((end, label, _)) = matching.next() else {
            continue;
        };
        if matching.next().is_some() {
            return Err(());
        }
        if let Some(quote) = source.get(offset..end)
            && quote.chars().count() <= 300
        {
            results.push(ResponseLabel {
                label,
                quote,
                offset,
            });
        }
    }
    Ok(results)
}

impl AnswerSources<'_> {
    pub(crate) fn chart_response_label(
        &self,
        question: &str,
    ) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        let Some((value, subject)) = response_label_question(question) else {
            return Ok(None);
        };
        let mut selected = None;
        for (index, passage) in self.passages.iter().enumerate() {
            let Ok(rows) = chart_response_labels(&passage.text, value, &subject) else {
                return Ok(None);
            };
            for row in rows {
                let Some(prefix) = passage.text.get(..row.offset) else {
                    return Ok(None);
                };
                let Some(offset) = i64::try_from(prefix.chars().count())
                    .ok()
                    .and_then(|count| passage.char_start.checked_add(count))
                else {
                    return Ok(None);
                };
                let location = (passage.paper_id, offset);
                if let Some((prior, _, _)) = &selected {
                    if prior != &location {
                        return Ok(None);
                    }
                } else {
                    selected = Some((location, index + 1, row));
                }
            }
        }
        let Some((_, marker, row)) = selected else {
            return Ok(None);
        };
        let mut answer = self.validate(&format!("{} [S{marker}].", row.label))?;
        let [citation] = answer.citations.as_mut_slice() else {
            return Ok(None);
        };
        citation.quote = row.quote.to_owned();
        Ok(Some(answer))
    }

    pub(crate) fn country_chart_gap(
        &self,
        labels: [&str; 2],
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
        let Some(rows) = percentage_rows(rows) else {
            return Ok(None);
        };
        let Some([(first, a), (second, b)]) = chart_gap(&rows, labels) else {
            return Ok(None);
        };
        let gap = a.abs_diff(b);
        let unit = if gap == 1 {
            "percentage point"
        } else {
            "percentage points"
        };
        self.validate(&format!(
            "**{gap} {unit}** ({first}: {a}%, {second}: {b}%) [S{marker}]."
        ))
        .map(Some)
    }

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
    fn reverse_lookup_needs_a_matching_chart_and_a_unique_percentage() {
        let question =
            "According to the report, how do 5% of residents describe local park maintenance?";
        let Some((value, subject)) = response_label_question(question) else {
            panic!("expected a response-label question");
        };
        let source = "Local park maintenance responses from residents %\n\nPoor condition 5%\n\nGood condition 95%";
        let found = chart_response_labels(source, value, &subject).unwrap_or_default();
        assert_eq!(found.first().map(|row| row.label), Some("Poor condition"));
        assert!(chart_response_labels(&source.replace("95%", "5%"), value, &subject).is_err());
        assert!(
            chart_response_labels(
                source,
                value,
                "residents describe the public transit system"
            )
            .is_ok_and(|rows| rows.is_empty())
        );
        assert!(
            chart_response_labels(
                source.split("\n\nGood").next().unwrap_or_default(),
                value,
                &subject
            )
            .is_ok_and(|rows| rows.is_empty())
        );
    }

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

    #[test]
    fn chart_gap_uses_unique_labels_and_rejects_aggregate_or_invalid_values() {
        let question = "What is the percentage-point difference between Northland and Eastland for respondents for whom local parks are important?";
        let Some((labels, condition)) = chart_gap_question(question) else {
            panic!("expected a supported question");
        };
        let chart = "Chart: Survey by country\nSeries: Local parks are important for us\nNorthland: 60% | Eastland: 57%";
        let rows = matched_rows(chart, &condition).and_then(percentage_rows);
        assert_eq!(
            rows.as_deref().and_then(|rows| chart_gap(rows, labels)),
            Some([("Northland", 60), ("Eastland", 57)])
        );
        assert!(
            chart_gap(
                &[("Northland", 60), ("Eastland", 57), ("Northland", 59)],
                labels
            )
            .is_none()
        );
        assert!(percentage_rows("Northland: 101% | Eastland: 57%").is_none());
        assert!(chart_gap_question(&question.replace("Eastland", "Among All")).is_none());
    }
}
