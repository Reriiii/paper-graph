//! Per-turn requirements and independent checks for two ordered rate witnesses.
use crate::{prompt::AnswerSources, validate::ValidatedAnswer};
use domain::error::AppError;
use search::hybrid::RetrievedPassage;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gap {
    NoHits,
    Refusal,
    MissingPart,
    MissingOperand,
}

/// Each gap may trigger one bounded action. All readers share the same budget.
pub(crate) struct TurnBudget {
    limit: usize,
    attempted: Vec<Gap>,
}

impl TurnBudget {
    pub(crate) fn new(rounds: u8) -> Self {
        Self {
            limit: usize::from(rounds.min(2)),
            attempted: Vec::new(),
        }
    }

    pub(crate) fn take(&mut self, gap: Gap) -> bool {
        if self.attempted.len() >= self.limit || self.attempted.contains(&gap) {
            return false;
        }
        self.attempted.push(gap);
        true
    }
}

pub(crate) struct RatePlan<'a> {
    pub(crate) labels: [&'a str; 2],
    periods: Option<(&'a str, &'a str)>,
}

pub(crate) enum Decision {
    Answer(ValidatedAnswer),
    Conflict,
    Missing,
}

struct Witness<'a> {
    slot: usize,
    excerpt: &'a str,
    value: Rate,
    passage: &'a RetrievedPassage,
}

// Hundredths of a percentage point. No rounding of unsupported precision.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Rate(i64);

impl Rate {
    pub(crate) fn read(literal: &str) -> Option<Self> {
        let (whole, fraction) = literal.split_once('.').unwrap_or((literal, "0"));
        if whole.is_empty()
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || !fraction.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let cents = match fraction.len() {
            1 => fraction.parse::<i64>().ok()?.checked_mul(10)?,
            2 => fraction.parse().ok()?,
            _ => return None,
        };
        Some(Self(
            whole
                .parse::<i64>()
                .ok()?
                .checked_mul(100)?
                .checked_add(cents)?,
        ))
    }
}

impl std::fmt::Display for Rate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let units = self.0.unsigned_abs();
        if self.0 < 0 {
            f.write_str("-")?;
        }
        write!(f, "{}", units / 100)?;
        let fraction = units % 100;
        if fraction != 0 {
            write!(f, ".{}", format!("{fraction:02}").trim_end_matches('0'))?;
        }
        Ok(())
    }
}

impl<'a> RatePlan<'a> {
    // The two requirements are independently readable. The subtraction
    // cannot run until both bind to compatible evidence.
    pub(crate) fn parse(question: &'a str) -> Option<Self> {
        if question.len() > 512 {
            return None;
        }
        let query = question.trim().trim_end_matches(['?', '.']);
        let (left, right, periods) = if let Some(rest) =
            query.strip_prefix("what is the percentage point difference between ")
        {
            let (left, right) = rest.split_once(" and ")?;
            if right.contains(" and ") {
                return None;
            }
            (left, right, None)
        } else if let Some(rest) = query.strip_prefix("how many percentage points higher is ") {
            let (left, right) = rest.split_once(" than ")?;
            (left, right, None)
        } else {
            let (base, rest) = query.strip_prefix("compared with ")?.split_once(", in ")?;
            let (current, rest) = rest.split_once(", how much higher is the increase rate of ")?;
            if !crate::verified::is_quarter(base)
                || !crate::verified::is_quarter(current)
                || current <= base
            {
                return None;
            }
            let (left, right) = rest.split_once(" than ")?;
            (left, right, Some((current, base)))
        };
        let labels = [left, right];
        if left == right
            || labels.iter().any(|label| {
                label.is_empty()
                    || label.len() > 96
                    || !label.starts_with(char::is_alphabetic)
                    || label.trim() != *label
                    || label.contains(" than ")
                    || !label
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || matches!(ch, ' ' | '-'))
            })
        {
            return None;
        }
        Some(Self { labels, periods })
    }

    fn witness<'s>(
        &self,
        sources: &AnswerSources<'s>,
        label: &str,
    ) -> Result<Option<Witness<'s>>, ()> {
        let mut found: Option<Witness<'s>> = None;
        for (slot, passage) in sources.passages.iter().enumerate() {
            for line in passage.text.lines().map(str::trim) {
                let normalized = line.to_ascii_lowercase();
                for (start, _) in normalized.match_indices(label) {
                    let Some((excerpt, value)) = self.read_record(line, start, label, passage)
                    else {
                        continue;
                    };
                    if let Some(first) = &found {
                        if first.value != value
                            || first.passage.paper_id != passage.paper_id
                            || first.passage.section != passage.section
                        {
                            return Err(());
                        }
                    } else {
                        found = Some(Witness {
                            slot,
                            excerpt,
                            value,
                            passage,
                        });
                    }
                }
            }
        }
        Ok(found)
    }

    fn read_record<'s>(
        &self,
        line: &'s str,
        start: usize,
        label: &str,
        passage: &RetrievedPassage,
    ) -> Option<(&'s str, Rate)> {
        let (prefix, record) = line.split_at_checked(start)?;
        let rest = record.get(label.len()..)?;
        let number = if let Some((current, base)) = self.periods {
            // Flattened chart labels may be embedded in a line. Require an
            // intact heading followed immediately by the ordered quarter pair.
            if !prefix.is_empty()
                && (!prefix.ends_with(' ') || !record.starts_with(char::is_uppercase))
            {
                return None;
            }
            let rest = rest.strip_prefix(' ')?;
            let (first, rest) = rest.split_once(' ')?;
            let (second, rest) = rest.split_once(' ')?;
            if !first.eq_ignore_ascii_case(current) || !second.eq_ignore_ascii_case(base) {
                return None;
            }
            rest
        } else {
            if start != 0 {
                return None;
            }
            rest.strip_prefix(": ")?
        };
        // Inspect only the bounded numeric prefix, even on a very long line.
        let end = number.bytes().take(23).position(|byte| byte == b'%')?;
        let (literal, tail) = number.split_at_checked(end)?;
        let suffix = tail.strip_prefix('%')?;
        if !suffix.is_empty() {
            self.periods?;
            // Some PDF pages end with the printed page number glued to '%'.
            let footer = suffix
                .parse::<i64>()
                .is_ok_and(|p| (passage.page_start..=passage.page_end).contains(&p));
            if !footer
                && !suffix
                    .strip_prefix(' ')
                    .is_some_and(|s| s.starts_with(char::is_uppercase))
            {
                return None;
            }
        }
        let excerpt = record.get(..record.len().checked_sub(suffix.len())?)?;
        let rate = Rate::read(literal)?;
        if excerpt.len() > 300 || (self.periods.is_none() && rate.0 > 10000) {
            return None;
        }
        Some((excerpt, rate))
    }

    /// A ranked batch may hide a contradictory observation. Require a
    /// complete, bounded literal lookup and the same witnesses in its scope.
    pub(crate) fn confirmed(
        &self,
        answer: &ValidatedAnswer,
        candidates: &[RetrievedPassage],
    ) -> bool {
        let all = AnswerSources::new(candidates);
        all.passages.len() == candidates.len()
            && answer.citations.len() == 2
            && answer.citations.iter().all(|citation| {
                candidates.iter().any(|hit| {
                    Some(hit.passage_id) == citation.passage_id
                        && hit.text.contains(&citation.quote)
                })
            })
            && self
                .labels
                .iter()
                .all(|label| matches!(self.witness(&all, label), Ok(Some(_))))
    }

    /// Preserve existing marker positions. Only replace distractors, never
    /// drop a competing observation or a known witness to fit the prompt.
    pub(crate) fn expand(
        &self,
        sources: &AnswerSources<'_>,
        candidates: Vec<RetrievedPassage>,
        limit: usize,
    ) -> Option<Vec<RetrievedPassage>> {
        if sources.passages.len() > limit || candidates.len() > limit {
            return None;
        }
        let mut batch = sources.passages.to_vec();
        let mut free = sources
            .passages
            .iter()
            .enumerate()
            .filter_map(|(index, old)| {
                let text = old.text.to_ascii_lowercase();
                (!self.labels.iter().any(|label| text.contains(label))
                    && !candidates.iter().any(|p| p.passage_id == old.passage_id))
                .then_some(index)
            })
            .collect::<Vec<_>>();
        let mut changed = false;
        for candidate in candidates {
            if sources
                .passages
                .iter()
                .any(|p| p.passage_id == candidate.passage_id)
            {
                continue;
            }
            if batch.len() < limit {
                batch.push(candidate);
            } else {
                *batch.get_mut(free.pop()?)? = candidate;
            }
            changed = true;
        }
        (changed && AnswerSources::new(&batch).passages.len() == batch.len()).then_some(batch)
    }

    pub(crate) fn evaluate(&self, sources: &AnswerSources<'_>) -> Result<Decision, AppError> {
        let [left, right] = self.labels.map(|label| self.witness(sources, label));
        let (Ok(a), Ok(b)) = (left, right) else {
            return Ok(Decision::Conflict);
        };
        let (Some(a), Some(b)) = (a, b) else {
            return Ok(Decision::Missing);
        };
        if a.passage.paper_id != b.passage.paper_id || a.passage.section != b.passage.section {
            return Ok(Decision::Conflict);
        }
        let Some(delta) = a.value.0.checked_sub(b.value.0) else {
            return Ok(Decision::Conflict);
        };
        let gap = Rate(delta);
        let unit = if delta.unsigned_abs() == 100 {
            "point"
        } else {
            "points"
        };
        let mut answer = sources.validate(&format!(
            "{gap} percentage {unit} ({}% [S{}] − {}% [S{}]).",
            a.value,
            a.slot + 1,
            b.value,
            b.slot + 1
        ))?;
        for (citation, witness) in answer.citations.iter_mut().zip([a, b]) {
            citation.quote = witness.excerpt.to_owned();
        }
        Ok(Decision::Answer(answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_charges_distinct_actions_once() {
        assert!(!TurnBudget::new(0).take(Gap::NoHits));
        let mut turn = TurnBudget::new(2);
        assert!(turn.take(Gap::NoHits));
        assert!(!turn.take(Gap::NoHits));
        assert!(turn.take(Gap::MissingOperand));
        assert!(!turn.take(Gap::MissingPart));
    }

    #[test]
    fn rates_are_exact_and_bounded() {
        for invalid in [
            "",
            "-2",
            "3e4",
            "NaN",
            "1.",
            "1.345",
            "2,0",
            "92233720368547759",
        ] {
            assert!(Rate::read(invalid).is_none());
        }
        assert_eq!(Rate::read("0.09").map(|n| n.0), Some(9));
        assert_eq!(Rate(-1).to_string(), "-0.01");
        assert_eq!(Rate(100).to_string(), "1");
    }

    #[test]
    fn no_relative_percent_or_ambiguous_order() {
        for invalid in [
            "how many percent higher is accuracy than precision?",
            "how many percentage points higher is a than b than c?",
            "what is the percentage point difference between a and b and c?",
            "how many percentage points higher is a than a?",
            "compared with 24q2, in 24q1, how much higher is the increase rate of a than b?",
        ] {
            assert!(RatePlan::parse(invalid).is_none());
        }
    }
}
