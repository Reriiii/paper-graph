//! Resolve answer-local citation markers against the passages sent to the model.

use domain::{
    dto::CitationView,
    enums::{AnswerFlag, Outcome},
};
use store::conversations::NewCitation;

use crate::prompt::{AnswerSources, preview};

pub(crate) const REFUSAL: &str = "NOT_FOUND";

/// Some models append source markers to the refusal sentinel.
pub(crate) fn is_model_refusal(output: &str) -> bool {
    let Some(tail) = output.trim().strip_prefix(REFUSAL) else {
        return false;
    };
    let mut groups = tail.trim().trim_end_matches('.').trim_end().split('[');
    groups.next() == Some("")
        && groups.all(|group| {
            group
                .trim_end()
                .strip_suffix(']')
                .is_some_and(|ids| ids.split(',').map(str::trim).all(is_numeric_marker))
        })
}

/// Final text and citation evidence for a completed answer stream.
#[derive(Debug, PartialEq)]
pub struct ValidatedAnswer {
    /// Text with unknown source IDs removed, or the user-facing refusal.
    pub text: String,
    /// Whether the sources answered the question.
    pub outcome: Outcome,
    /// Valid citations in order of occurrence.
    pub citations: Vec<CitationView>,
    /// Validation findings, each reported at most once.
    pub flags: Vec<AnswerFlag>,
}

impl ValidatedAnswer {
    /// The retrieval gate and an explicit model refusal use the same result.
    pub fn not_found() -> Self {
        Self {
            text: "I couldn't find this in the papers in this topic.".into(),
            outcome: Outcome::NotFound,
            citations: Vec::new(),
            flags: Vec::new(),
        }
    }

    /// Freeze display information so a deleted paper can still be identified later.
    pub fn snapshots(&self) -> Vec<NewCitation> {
        self.citations
            .iter()
            .map(|citation| NewCitation {
                marker: citation.marker.clone(),
                passage_id: citation.passage_id,
                snapshot_paper_title: citation.paper_title.clone(),
                snapshot_page: citation.page.clone(),
                snapshot_quote: citation.quote.clone(),
            })
            .collect()
    }
}

impl AnswerSources<'_> {
    /// Publish a concise answer and the individually cited claims that survive validation.
    pub(crate) fn validate_chat(
        &self,
        output: &str,
        requested_difference: bool,
        expected_parts: usize,
    ) -> Result<(ValidatedAnswer, Vec<usize>), domain::error::AppError> {
        let mut published = ValidatedAnswer::not_found();
        let mut incomplete = requested_difference;
        let mut covered_parts = vec![false; expected_parts];
        let mut section = None;
        for line in output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            let claim = if let Some((label, rest)) = answer_label(line) {
                match label.as_str() {
                    "missing" => {
                        incomplete = true;
                        continue;
                    }
                    "answer" | "evidence" => rest.trim(),
                    numbered if numbered.starts_with("part ") => {
                        section = numbered
                            .get("part ".len()..)
                            .and_then(|n| n.parse::<usize>().ok())
                            .and_then(|n| n.checked_sub(1));
                        rest.trim()
                    }
                    _ => line,
                }
            } else {
                line
            };
            if is_model_refusal(claim)
                || answer_label(claim).is_some_and(|(label, _)| label == "missing")
            {
                incomplete = true;
                continue;
            }
            for part in chat_claims(claim) {
                let Some(mut checked) = self.check_claim(part)? else {
                    incomplete = true;
                    continue;
                };
                if let Some(covered) = section.and_then(|index| covered_parts.get_mut(index)) {
                    *covered = true;
                }
                if published.outcome == Outcome::NotFound {
                    published = checked;
                } else {
                    published.text.push_str("\n\n");
                    published.text.push_str(&checked.text);
                    published.citations.append(&mut checked.citations);
                    for flag in checked.flags {
                        if !published.flags.contains(&flag) {
                            published.flags.push(flag);
                        }
                    }
                }
                if published.citations.len() > 512 {
                    return Err(domain::error::AppError::ModelUnavailable {
                        reason: "Too many citations in the response. Try a narrower question."
                            .into(),
                    });
                }
            }
        }
        incomplete |= expected_parts > 1 && covered_parts.contains(&false);
        if incomplete && published.outcome == Outcome::Answered {
            published.text.push_str(
                "\n\nSome parts of the question could not be verified in the available passages.",
            );
        }
        let missing = if expected_parts > 1 {
            covered_parts
                .iter()
                .enumerate()
                .filter_map(|(index, covered)| (!covered).then_some(index))
                .collect()
        } else {
            Vec::new()
        };
        Ok((published, missing))
    }

    fn check_claim(&self, claim: &str) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        if let Some(quoted) = claim.strip_prefix("> ") {
            let Some((quote, marker)) = quoted.rsplit_once(" [") else {
                return Ok(None);
            };
            let Some(marker) = marker
                .trim_end_matches(['.', '!', '?'])
                .strip_suffix(']')
                .filter(|id| is_numeric_marker(id))
            else {
                return Ok(None);
            };
            let Some(source) = self
                .resolve(marker)
                .and_then(|passage| complete_quotation(&passage.text, quote))
            else {
                return Ok(None);
            };
            let mut checked = self.validate(claim)?;
            if let [citation] = checked.citations.as_mut_slice() {
                citation.quote = source.chars().take(300).collect();
                return Ok(Some(checked));
            }
            return Ok(None);
        }
        let Some(prose) = trailing_citations(claim).and_then(|end| claim.get(..end)) else {
            return Ok(None);
        };
        if !prose.chars().any(char::is_alphabetic) || has_number(prose) {
            return Ok(None);
        }
        let mut checked = self.validate(claim)?;
        let Some(end) = trailing_citations(&checked.text).filter(|_| !checked.citations.is_empty())
        else {
            return Ok(None);
        };
        if let Some((statement, markers)) = checked.text.split_at_checked(end)
            && let Some(mark) = statement
                .chars()
                .next_back()
                .filter(|ch| matches!(*ch, '.' | '!' | '?'))
            && let Some(statement) = statement.strip_suffix(mark)
        {
            checked.text = format!(
                "{} {}{mark}",
                statement.trim_end(),
                markers.trim().trim_end_matches(['.', '!', '?'])
            );
        }
        Ok(Some(checked))
    }

    /// Validate the complete answer after joining the streamed deltas.
    pub fn validate(&self, output: &str) -> Result<ValidatedAnswer, domain::error::AppError> {
        if is_model_refusal(output) {
            return Ok(ValidatedAnswer::not_found());
        }

        let mut answer = ValidatedAnswer {
            text: String::with_capacity(output.len()),
            outcome: Outcome::Answered,
            citations: Vec::new(),
            flags: Vec::new(),
        };
        let mut removed = false;
        let mut uncited = false;
        let mut paragraph_start = None;
        for line in output.split_inclusive('\n') {
            if line.trim().is_empty() {
                uncited |= paragraph_start.take() == Some(answer.citations.len());
                answer.text.push_str(line);
                continue;
            }
            paragraph_start.get_or_insert(answer.citations.len());
            removed |= self.validate_line(line, &mut answer)?;
        }
        uncited |= paragraph_start == Some(answer.citations.len());
        if removed {
            answer.flags.push(AnswerFlag::InvalidCitationsRemoved);
        }
        if uncited {
            answer.flags.push(AnswerFlag::HasUncitedParagraphs);
        }
        Ok(answer)
    }

    // Splitting at every opening bracket keeps the scan linear even for unmatched brackets.
    fn validate_line(
        &self,
        line: &str,
        answer: &mut ValidatedAnswer,
    ) -> Result<bool, domain::error::AppError> {
        let mut parts = line.split('[');
        answer.text.push_str(parts.next().unwrap_or_default());
        let mut removed = false;
        for part in parts {
            let Some((group, rest)) = part.split_once(']') else {
                answer.text.push('[');
                answer.text.push_str(part);
                continue;
            };
            let ids = group.split(',').map(str::trim_start);
            if !ids.clone().all(is_numeric_marker) {
                answer.text.push('[');
                answer.text.push_str(part);
                continue;
            }
            let mut first = true;
            for id in ids {
                let Some(passage) = self.resolve(id) else {
                    removed = true;
                    continue;
                };
                answer.text.push_str(if first { "[" } else { ", " });
                first = false;
                answer.text.push_str(id);
                // Every occurrence makes a durable copy of the title, page and quote.
                if answer.citations.len() >= 512 {
                    return Err(domain::error::AppError::ModelUnavailable {
                        reason: "Too many citations in the response. Try a narrower question."
                            .into(),
                    });
                }
                let source = preview(passage, id.to_owned());
                answer.citations.push(CitationView {
                    marker: source.marker,
                    paper_id: Some(source.paper_id),
                    passage_id: Some(passage.passage_id),
                    paper_title: source.paper_title,
                    page: source.page,
                    quote: source.quote,
                });
            }
            if !first {
                answer.text.push(']');
            }
            answer.text.push_str(rest);
        }
        Ok(removed)
    }

    fn resolve(&self, id: &str) -> Option<&search::hybrid::RetrievedPassage> {
        let digits = id.strip_prefix('S')?;
        if digits.starts_with('0') {
            return None;
        }
        self.passages
            .get(digits.parse::<usize>().ok()?.checked_sub(1)?)
    }
}

fn answer_label(line: &str) -> Option<(String, &str)> {
    let (heading, body) = line.split_once(':')?;
    let label = heading
        .trim_matches(|ch: char| ch.is_whitespace() || matches!(ch, '*' | '_' | '#'))
        .to_ascii_lowercase();
    let body = if heading.trim_start().starts_with("**") {
        body.strip_prefix("**").unwrap_or(body)
    } else {
        body
    };
    Some((label, body))
}

fn trailing_citations(claim: &str) -> Option<usize> {
    let unpunctuated = claim.trim_end_matches(['.', '!', '?', '*']).trim_end();
    let mut prose = unpunctuated;
    while let Some((prefix, group)) = prose.rsplit_once('[') {
        if !group
            .strip_suffix(']')
            .is_some_and(|ids| ids.split(',').map(str::trim).all(is_numeric_marker))
        {
            break;
        }
        prose = prefix.trim_end();
    }
    (prose.len() < unpunctuated.len()).then_some(prose.len())
}

fn has_number(prose: &str) -> bool {
    prose.split('[').enumerate().any(|(index, part)| {
        let text = if index > 0
            && let Some((group, tail)) = part.split_once(']')
            && group.split(',').map(str::trim).all(is_numeric_marker)
        {
            tail
        } else {
            part
        };
        text.chars().any(char::is_numeric)
            || text.split(|ch: char| !ch.is_alphabetic()).any(|word| {
                matches!(
                    word.to_ascii_lowercase().as_str(),
                    "zero"
                        | "one"
                        | "two"
                        | "three"
                        | "four"
                        | "five"
                        | "six"
                        | "seven"
                        | "eight"
                        | "nine"
                        | "ten"
                        | "eleven"
                        | "twelve"
                        | "thirteen"
                        | "fourteen"
                        | "fifteen"
                        | "sixteen"
                        | "seventeen"
                        | "eighteen"
                        | "nineteen"
                        | "twenty"
                        | "thirty"
                        | "forty"
                        | "fifty"
                        | "sixty"
                        | "seventy"
                        | "eighty"
                        | "ninety"
                        | "percent"
                        | "percentage"
                        | "hundred"
                        | "thousand"
                        | "million"
                        | "billion"
                )
            })
    })
}

fn chat_claims(mut line: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        line = line.trim_start();
        if line.is_empty() {
            return None;
        }
        if line.starts_with("> ") {
            return Some(std::mem::take(&mut line));
        }
        for (index, ch) in line.match_indices(['.', '!', '?']) {
            let end = index + ch.len();
            let (prose, after) = line.split_at_checked(end)?;
            if !after.starts_with(char::is_whitespace) || abbreviation(prose) {
                continue;
            }
            // Some models put citation markers after the sentence punctuation.
            let mut tail = after.trim_start();
            while let Some((ids, rest)) = tail.strip_prefix('[').and_then(|s| s.split_once(']')) {
                if !ids.split(',').map(str::trim).all(is_numeric_marker) {
                    break;
                }
                tail = rest.trim_start();
            }
            let (claim, rest) = line.split_at_checked(line.len() - tail.len())?;
            line = rest;
            return Some(claim.trim_end());
        }
        Some(std::mem::take(&mut line))
    })
}

fn abbreviation(claim: &str) -> bool {
    let word = claim.split_whitespace().next_back().unwrap_or_default();
    matches!(
        word.to_ascii_lowercase().as_str(),
        "e.g." | "i.e." | "vs." | "fig." | "al." | "dr." | "eq." | "no."
    )
}

fn complete_quotation<'a>(source: &'a str, quote: &str) -> Option<&'a str> {
    if quote.len() > 2500 || quote.contains('\n') {
        return None;
    }
    let first = quote.split_whitespace().next()?;
    for (start, _) in source.match_indices(first).take(128) {
        let before = &source[..start];
        if !before.trim_end_matches([' ', '\t', '\r']).ends_with('\n')
            && !before.trim_end().ends_with(['.', '?', '!'])
            && !before.trim().is_empty()
        {
            continue;
        }
        let remainder = &source[start..];
        let mut end = 0;
        let matches = quote.split_whitespace().all(|expected| {
            let rest = remainder[end..].trim_start();
            let Some(word) = rest.split_whitespace().next() else {
                return false;
            };
            end = remainder.len() - rest.len() + word.len();
            expected == word
        });
        if !matches {
            continue;
        }
        let actual = &remainder[..end];
        let after = &remainder[end..];
        if after.trim().is_empty()
            || after
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with('\n')
            || (actual.ends_with(['.', '?', '!']) && after.starts_with(char::is_whitespace))
        {
            return Some(actual);
        }
    }
    None
}

fn is_numeric_marker(id: &str) -> bool {
    id.strip_prefix('S')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}
