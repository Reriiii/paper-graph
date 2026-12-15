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
    /// Publish numeric findings as complete quotations from the cited passage.
    pub(crate) fn validate_numeric_evidence(
        &self,
        output: &str,
    ) -> Result<ValidatedAnswer, domain::error::AppError> {
        let mut published = ValidatedAnswer::not_found();
        let mut quotes = 0;
        let mut withheld = false;
        for paragraph in output
            .split("\n\n")
            .map(str::trim)
            .filter(|p| !p.is_empty() && !is_model_refusal(p))
        {
            let numeric = paragraph.split('[').enumerate().any(|(i, part)| {
                let prose = if i > 0 {
                    if let Some((group, remaining)) = part.split_once(']')
                        && group.split(',').map(str::trim).all(is_numeric_marker)
                    {
                        remaining
                    } else {
                        part
                    }
                } else {
                    part
                };
                prose.chars().any(|ch| ch.is_numeric())
                    || prose.split(|ch: char| !ch.is_alphabetic()).any(|word| {
                        word.eq_ignore_ascii_case("percent")
                            || word.eq_ignore_ascii_case("percentage")
                    })
            });
            let mut answer = self.validate_buffered(paragraph)?;
            if answer.outcome != Outcome::Answered {
                withheld = true;
                continue;
            }
            if numeric {
                let quotation = paragraph
                    .strip_prefix("> ")
                    .and_then(|text| text.rsplit_once(" ["));
                let Some((quote, marker)) = quotation else {
                    withheld = true;
                    continue;
                };
                let Some(passage) = marker
                    .strip_suffix(']')
                    .and_then(|marker| self.resolve(marker))
                else {
                    withheld = true;
                    continue;
                };
                let Some(source) = complete_quotation(&passage.text, quote) else {
                    withheld = true;
                    continue;
                };
                let [citation] = answer.citations.as_mut_slice() else {
                    withheld = true;
                    continue;
                };
                citation.quote = source.chars().take(300).collect();
                quotes += 1;
            }
            if published.outcome == Outcome::NotFound {
                published = answer;
            } else {
                published.text.push_str("\n\n");
                published.text.push_str(&answer.text);
                published.citations.extend(answer.citations);
            }
            if published.citations.len() > 512 {
                return Err(domain::error::AppError::ModelUnavailable {
                    reason: "Too many citations in the response. Try a narrower question.".into(),
                });
            }
        }
        if withheld || (published.outcome == Outcome::Answered && quotes == 0) {
            published.text.push_str("\n\nSome numerical findings could not be verified as complete quotations in the available passages.");
        }
        Ok(published)
    }

    /// Withhold a buffered draft if its citation markers or paragraph coverage are invalid.
    pub(crate) fn validate_buffered(
        &self,
        output: &str,
    ) -> Result<ValidatedAnswer, domain::error::AppError> {
        let answer = self.validate(output)?;
        if answer.outcome == Outcome::Answered
            && (answer.citations.is_empty() || !answer.flags.is_empty())
        {
            return Ok(ValidatedAnswer::not_found());
        }
        Ok(answer)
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

fn complete_quotation<'a>(source: &'a str, quote: &str) -> Option<&'a str> {
    if quote.len() > 2500 || quote.contains('\n') {
        return None;
    }
    let first = quote.split_whitespace().next()?;
    for (start, _) in source.match_indices(first).take(128) {
        let before = &source[..start];
        if !before.trim_end_matches([' ', '\t', '\r']).ends_with('\n')
            && !before.trim_end().ends_with(['.', '?', '!', ':'])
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
