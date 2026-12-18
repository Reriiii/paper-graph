//! Count differences whose operands can be traced to compatible table rows.

use search::hybrid::RetrievedPassage;

use crate::{prompt::AnswerSources, validate::ValidatedAnswer};

struct CountQuestion<'a> {
    metric: &'a str,
    first: &'a str,
    second: &'a str,
}

impl<'a> CountQuestion<'a> {
    fn parse(question: &'a str) -> Option<Self> {
        let mut question = question.trim().trim_end_matches(['?', '.']);
        let normalized = question.to_ascii_lowercase();
        let (lower, leading_second) =
            if let Some(compared) = normalized.strip_prefix("compared to ") {
                let (second, remainder) = compared.split_once(", ")?;
                let start = "compared to ".len();
                let second = question.get(start..start + second.len())?;
                question = question.get(normalized.len() - remainder.len()..)?;
                (remainder, Some(second))
            } else {
                (normalized.as_str(), None)
            };
        let rest = lower.strip_prefix("how many more ")?;
        let (metric, rest) = rest
            .split_once(" does ")
            .or_else(|| rest.split_once(" did "))?;
        let prefix_len = "how many more ".len();
        let metric = question.get(prefix_len..prefix_len + metric.len())?;
        let first_start = lower.len() - rest.len();
        let (first, second) = if let Some(second) = leading_second {
            let first = rest
                .strip_suffix(" have")
                .or_else(|| rest.strip_suffix(" report"))?;
            (
                question.get(first_start..first_start + first.len())?,
                second,
            )
        } else {
            let (first, second) = [
                " have compared to ",
                " have than ",
                " report compared to ",
                " report than ",
            ]
            .into_iter()
            .find_map(|separator| rest.split_once(separator))?;
            let first = question.get(first_start..first_start + first.len())?;
            let second = question.get(question.len() - second.len()..)?;
            (first, second)
        };
        (plain_label(metric) && plain_label(first) && plain_label(second) && !same(first, second))
            .then_some(Self {
                metric,
                first,
                second,
            })
    }
}

struct Row<'a> {
    index: usize,
    passage: &'a RetrievedPassage,
    caption: &'a str,
    label: &'a str,
    value: i64,
    fields: Vec<(&'a str, &'a str)>,
}

impl<'a> Row<'a> {
    fn read(index: usize, passage: &'a RetrievedPassage, metric: &str) -> Option<Self> {
        let (caption, cells) = passage.text.split_once('\n')?;
        if passage.page_start != passage.page_end
            || !caption.to_ascii_lowercase().starts_with("table ")
            || cells.contains('\n')
            || cells.len() > 1200
        {
            return None;
        }
        let fields = cells
            .split(" | ")
            .map(|cell| {
                cell.split_once(": ")
                    .filter(|(key, value)| !key.is_empty() && !value.is_empty())
            })
            .collect::<Option<Vec<_>>>()?;
        let (key, label) = *fields.first()?;
        if !["dataset", "model", "method", "system", "approach", "name"]
            .iter()
            .any(|heading| same(key, heading))
            || !plain_label(label)
        {
            return None;
        }
        let mut counts = fields.iter().filter(|(key, _)| same(key, metric));
        let (metric_key, count) = counts.next()?;
        if counts.next().is_some() {
            return None;
        }
        let excerpt = passage.text.chars().take(300).collect::<String>();
        if !excerpt
            .split(" | ")
            .filter_map(|cell| cell.split_once(": "))
            .any(|(key, value)| key == *metric_key && value == *count)
        {
            return None;
        }
        Some(Self {
            index,
            passage,
            caption,
            label,
            value: parse_count(count)?,
            fields,
        })
    }

    fn comparable(&self, other: &Self, metric: &str) -> bool {
        self.passage.paper_id == other.passage.paper_id
            && self.passage.page_start == other.passage.page_start
            && self.caption == other.caption
            && self.fields.len() == other.fields.len()
            && self.fields.iter().zip(&other.fields).skip(1).all(
                |((left_key, left), (right_key, right))| {
                    same(left_key, right_key)
                        && (same(left_key, metric)
                            || same(left, right)
                            || (other_measurement(left_key)
                                && parse_count(left).is_some()
                                && parse_count(right).is_some()))
                },
            )
    }
}

fn same(first: &str, second: &str) -> bool {
    first.trim().eq_ignore_ascii_case(second.trim())
}

fn plain_label(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text.chars().any(char::is_alphabetic)
        && text
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '.' | '\'' | '’'))
}

fn other_measurement(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    label.split_whitespace().last().is_some_and(|last| {
        matches!(
            last,
            "count"
                | "entity"
                | "entities"
                | "pairs"
                | "tokens"
                | "samples"
                | "images"
                | "questions"
                | "answers"
        )
    })
}

pub(crate) fn parse_count(text: &str) -> Option<i64> {
    let text = text.trim();
    let mut groups = text.split(',');
    let first = groups.next()?;
    if first.is_empty() || !first.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if groups.clone().next().is_none() {
        return first.parse().ok();
    }
    if first.len() > 3 {
        return None;
    }
    groups.try_fold(first.parse::<i64>().ok()?, |value, group| {
        if group.len() != 3 || !group.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        value.checked_mul(1000)?.checked_add(group.parse().ok()?)
    })
}

fn format_count(value: i64) -> String {
    let digits = value.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(digit);
    }
    formatted
}

pub(crate) fn is_count_comparison(question: &str) -> bool {
    CountQuestion::parse(question).is_some()
}

pub(crate) fn count_operands(question: &str) -> Option<(&str, [&str; 2])> {
    let question = CountQuestion::parse(question)?;
    Some((question.metric, [question.first, question.second]))
}

impl AnswerSources<'_> {
    pub(crate) fn verify_count_difference(&self, question: &str) -> Option<ValidatedAnswer> {
        let question = CountQuestion::parse(question)?;
        let rows = self
            .passages
            .iter()
            .enumerate()
            .filter_map(|(index, passage)| Row::read(index, passage, question.metric))
            .collect::<Vec<_>>();
        let mut pairs = rows
            .iter()
            .filter(|row| same(row.label, question.first))
            .flat_map(|first| {
                rows.iter()
                    .filter(move |second| {
                        same(second.label, question.second)
                            && first.comparable(second, question.metric)
                    })
                    .map(move |second| (first, second))
            });
        let (first, second) = pairs.next()?;
        if pairs.next().is_some() {
            return None;
        }
        let first_id = first.index + 1;
        let second_id = second.index + 1;
        let difference = first.value.abs_diff(second.value);
        let difference = format_count(i64::try_from(difference).ok()?);
        let direction = if first.value < second.value {
            "fewer"
        } else {
            "more"
        };
        let output = format!(
            "{} has {difference} {direction} {} than {} [S{first_id}, S{second_id}].\n\n{} has {} [S{first_id}], and {} has {} [S{second_id}].",
            first.label,
            question.metric,
            second.label,
            first.label,
            format_count(first.value),
            second.label,
            format_count(second.value),
        );
        let mut answer = self.validate(&output).ok()?;
        for citation in &mut answer.citations {
            let row = if citation.passage_id == Some(first.passage.passage_id) {
                first
            } else {
                second
            };
            citation.quote = row.passage.text.chars().take(300).collect();
        }
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use domain::ids::{PaperId, PassageId};

    fn passage(id: i64, row: &str) -> RetrievedPassage {
        RetrievedPassage {
            passage_id: PassageId::new(id),
            paper_id: PaperId::new(1),
            paper_title: "Dataset comparison".into(),
            year: None,
            page_start: 2,
            page_end: 2,
            section: None,
            text: format!("Table 1: Dataset comparison\n{row}"),
            char_start: 0,
            char_end: 60,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }
    }

    #[test]
    fn counts_are_exact_and_must_have_valid_grouping() {
        assert_eq!(parse_count("75,680"), Some(75680));
        assert_eq!(parse_count("0"), Some(0));
        for invalid in ["75,68", "-5", "5.0", "5%", "99,999,999,999,999,999,999"] {
            assert_eq!(parse_count(invalid), None);
        }
        assert_eq!(format_count(71980), "71,980");
    }

    #[test]
    fn count_difference_refuses_mismatched_conditions_and_ambiguous_rows() {
        let question = "How many more QA pairs does Cedar have than Juniper?";
        let first = passage(1, "Dataset: Cedar | Split: Train | QA Pairs: 12");
        let second = passage(2, "Dataset: Juniper | Split: Test | QA Pairs: 7");
        assert!(
            AnswerSources::new(&[first.clone(), second])
                .verify_count_difference(question)
                .is_none()
        );
        let second = passage(3, "Dataset: Juniper | Split: Train | QA Pairs: 7");
        assert!(
            AnswerSources::new(&[first.clone(), second.clone()])
                .verify_count_difference(question)
                .is_some()
        );
        let conflicting = passage(4, "Dataset: Juniper | Split: Train | QA Pairs: 8");
        assert!(
            AnswerSources::new(&[first, second, conflicting])
                .verify_count_difference(question)
                .is_none()
        );
    }
}
