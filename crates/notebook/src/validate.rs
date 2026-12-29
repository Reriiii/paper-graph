//! Resolve answer-local citation markers against the passages sent to the model.

use domain::{
    dto::CitationView,
    enums::{AnswerFlag, Outcome},
    ids::PassageId,
};
use std::collections::HashSet;
use store::conversations::NewCitation;

use crate::prompt::{AnswerSources, preview};

mod excerpt;
mod quantity;
pub(crate) mod scope;

pub(crate) const REFUSAL: &str = "NOT_FOUND";
const INCOMPLETE_NOTICE: &str =
    "\n\nSome parts of the question could not be verified in the available passages.";

pub(crate) struct RecoveryClaims<'a> {
    pub(crate) parts: &'a [usize],
    pub(crate) new_sources: &'a HashSet<PassageId>,
}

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
    /// Append new, independently validated claims without rewriting the first answer.
    /// Source positions must remain stable for all citations in the first answer.
    pub(crate) fn append_recovery(&mut self, mut recovered: Self, incomplete: bool) -> bool {
        if recovered.outcome != Outcome::Answered
            || self
                .citations
                .len()
                .saturating_add(recovered.citations.len())
                > 512
        {
            return false;
        }
        if self.text.ends_with(INCOMPLETE_NOTICE) {
            self.text
                .truncate(self.text.len() - INCOMPLETE_NOTICE.len());
        }
        self.text.push_str("\n\n");
        self.text.push_str(&recovered.text);
        self.citations.append(&mut recovered.citations);
        for flag in recovered.flags {
            if !self.flags.contains(&flag) {
                self.flags.push(flag);
            }
        }
        if incomplete {
            self.text.push_str(INCOMPLETE_NOTICE);
        }
        true
    }
    const NOT_FOUND: &str = "I couldn't find this in the papers in this topic.";

    pub(crate) fn vietnamese(question: &str) -> bool {
        // Detect Vietnamese-specific letters without treating every accent as Vietnamese.
        question
            .chars()
            .any(|c| matches!(c, 'đ' | 'Đ' | 'ơ' | 'Ơ' | 'ư' | 'Ư' | 'ă' | 'Ă' | 'Ạ'..='ỹ'))
            || question.to_lowercase().contains("là gì")
    }

    // Keep specific guidance (e.g. an image-only PDF) intact.
    pub(crate) fn scope_refusal(&mut self, question: &str, papers: usize) {
        if self.outcome != Outcome::NotFound || self.text != Self::NOT_FOUND {
            return;
        }
        let vietnamese = Self::vietnamese(question);
        self.text = match (vietnamese, papers) {
            (true, 0) => {
                "Chưa tìm thấy đủ bằng chứng trong các tài liệu của chủ đề này để trả lời."
            }
            (true, 1) => "Chưa tìm thấy đủ bằng chứng trong tài liệu đã chọn để trả lời.",
            (true, _) => "Chưa tìm thấy đủ bằng chứng trong các tài liệu đã chọn để trả lời.",
            (false, 0) => Self::NOT_FOUND,
            (false, 1) => "I couldn't find enough evidence in the selected paper to answer this.",
            (false, _) => "I couldn't find enough evidence in the selected papers to answer this.",
        }
        .into();
    }

    /// The retrieval gate and an explicit model refusal use the same result.
    pub fn not_found() -> Self {
        Self {
            text: Self::NOT_FOUND.into(),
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
        recovery: Option<&RecoveryClaims<'_>>,
        simple_question: Option<&str>,
    ) -> Result<(ValidatedAnswer, Vec<usize>), domain::error::AppError> {
        let mut published = ValidatedAnswer::not_found();
        if expected_parts == 1
            && !requested_difference
            && recovery.is_none()
            && simple_question.is_some_and(|question| self.conflicting_values(question))
        {
            return Ok((published, Vec::new()));
        }
        let scope = simple_question
            .filter(|_| expected_parts == 1)
            .map(|question| scope::Scope::new(question, self));
        // Do not use a repaired summary to stand in for separate rejected evidence.
        let standalone = output.len() <= 1024 && !output.trim().contains('\n');
        let mut incomplete = requested_difference;
        let mut covered_parts = vec![false; expected_parts];
        let mut section = recovery.and_then(|restriction| match restriction.parts {
            [part] => Some(*part),
            _ => None,
        });
        for line in output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            let normalized = chat_markers(line);
            let repaired = normalized != line
                && (line.contains('【') || line.contains("[ ") || line.contains(" ]"));
            let line = normalized.as_str();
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
                        if section == Some(0)
                            && let Some(RecoveryClaims { parts: [part], .. }) = recovery
                        {
                            section = Some(*part);
                        }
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
                if is_model_refusal(part)
                    || answer_label(part).is_some_and(|(label, _)| label == "missing")
                    || expected_parts > 1 && signals_evidence_gap(part)
                {
                    incomplete = true;
                    continue;
                }
                if recovery.is_some_and(|restriction| {
                    !section.is_some_and(|index| restriction.parts.contains(&index))
                }) || recovery.is_some() && !part.starts_with("> ")
                {
                    continue;
                }
                let Some(mut checked) = self.check_claim(part)? else {
                    incomplete = true;
                    continue;
                };
                if scope
                    .as_ref()
                    .is_some_and(|s| !s.accepts(self, &mut checked))
                {
                    incomplete = true;
                    continue;
                }
                if repaired
                    && !checked.text.starts_with("> ")
                    && (!standalone || !self.repaired_prose_matches(&checked))
                {
                    incomplete = true;
                    continue;
                }
                if recovery.is_some_and(|restriction| {
                    !checked.citations.iter().any(|citation| {
                        citation
                            .passage_id
                            .is_some_and(|id| restriction.new_sources.contains(&id))
                    })
                }) {
                    continue;
                }
                if let Some(question) = simple_question
                    && expected_parts == 1
                    && published.citations.len() < 32
                    && checked.citations.len() <= 10
                {
                    excerpt::focus(self, &mut checked, question);
                }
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
        if published.outcome == Outcome::NotFound
            && let Some(RecoveryClaims {
                parts: [part],
                new_sources,
            }) = recovery
            && let Some(answer) = self.recover_exact_lines(output, new_sources)?
        {
            if let Some(covered) = covered_parts.get_mut(*part) {
                *covered = true;
            }
            published = answer;
        }
        if published.outcome == Outcome::NotFound
            && !requested_difference
            && expected_parts == 1
            && recovery.is_none()
            && let Some(question) = simple_question
            && output.len() <= 512
            && let Some(quote) = self.quantity_quote(question, &chat_markers(output))
            && let Some(mut checked) = self.check_claim(&quote)?
            && scope.as_ref().is_none_or(|s| s.accepts(self, &mut checked))
        {
            if output.trim().contains('\n') {
                checked.text.push_str(INCOMPLETE_NOTICE);
            }
            return Ok((checked, Vec::new()));
        }
        incomplete |= expected_parts > 1 && covered_parts.contains(&false);
        if recovery.is_none() && incomplete && published.outcome == Outcome::Answered {
            published.text.push_str(INCOMPLETE_NOTICE);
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

    // A repaired marker can point to an unrelated excerpt. Require lexical
    // support before admitting prose that would otherwise have no citation.
    fn repaired_prose_matches(&self, answer: &ValidatedAnswer) -> bool {
        let [citation] = answer.citations.as_slice() else {
            return false;
        };
        let Some(source) = self.resolve(&citation.marker) else {
            return false;
        };
        if answer.text.len() > 1024 || source.text.len() > 32768 {
            return false;
        }
        let prose = answer.text.to_ascii_lowercase();
        let source = source.text.to_ascii_lowercase();
        let words = source
            .split(|ch: char| !ch.is_alphabetic())
            .collect::<HashSet<_>>();
        let significant = prose
            .split(|ch: char| !ch.is_alphabetic())
            .filter(|s| s.len() >= 4)
            .collect::<HashSet<_>>();
        if ["only", "never", "without"]
            .iter()
            .any(|word| significant.contains(word) && !words.contains(word))
        {
            return false;
        }
        let supported = significant.intersection(&words).count();
        supported >= 2 && supported * 2 >= significant.len()
    }

    // Small readers sometimes put one source marker before a list of copied
    // lines. Recover only independently checked source text in this case.
    fn recover_exact_lines(
        &self,
        output: &str,
        new_sources: &HashSet<PassageId>,
    ) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        let cited = self.validate(output)?.citations;
        let mut eligible = self.passages.iter().enumerate().filter(|(_, source)| {
            new_sources.contains(&source.passage_id)
                && cited
                    .iter()
                    .any(|citation| citation.passage_id == Some(source.passage_id))
        });
        let Some((index, source)) = eligible.next() else {
            return Ok(None);
        };
        if eligible.next().is_some() {
            return Ok(None);
        }
        let marker = format!("S{}", index + 1);
        for line in output.lines().take(40) {
            let line = line.trim().trim_start_matches("> ").trim_start();
            let line = match answer_label(line) {
                Some((label, rest))
                    if label
                        .strip_prefix("part ")
                        .is_some_and(|part| part.parse::<usize>().is_ok()) =>
                {
                    rest.trim().trim_start_matches("> ").trim_start()
                }
                _ => line,
            };
            let line = line
                .strip_prefix(&format!("[{marker}]"))
                .unwrap_or(line)
                .trim_start();
            let line = line
                .split_once(" [S")
                .map_or(line, |(prefix, _)| prefix)
                .trim_end();
            let line = unescape_source(line);
            if let Some(excerpt) = exact_source_line(&source.text, &line) {
                let mut answer = self.validate(&format!("> {excerpt} [{marker}]"))?;
                if let [citation] = answer.citations.as_mut_slice() {
                    citation.quote = excerpt.chars().take(300).collect();
                    return Ok(Some(answer));
                }
            }
        }
        Ok(None)
    }

    fn check_claim(&self, claim: &str) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        let quoted = claim.strip_prefix("> ").or_else(|| {
            let end = trailing_citations(claim)?;
            has_number(claim.get(..end)?).then_some(claim)
        });
        if let Some(quoted) = quoted {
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
            let unescaped = unescape_source(quote);
            let Some(source) = self.resolve(marker).and_then(|passage| {
                complete_quotation(&passage.text, quote)
                    .or_else(|| complete_quotation(&passage.text, &unescaped))
                    .or_else(|| {
                        let punctuation = claim
                            .chars()
                            .next_back()
                            .filter(|ch| matches!(ch, '.' | '!' | '?'))?;
                        if claim.starts_with("> ") || unescaped.ends_with(['.', '!', '?']) {
                            return None;
                        }
                        complete_quotation(&passage.text, &format!("{unescaped}{punctuation}"))
                    })
            }) else {
                return Ok(None);
            };
            let mut checked = if claim.starts_with("> ") {
                self.validate(claim)?
            } else {
                self.validate(&format!("> {source} [{marker}]"))?
            };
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

    pub(crate) fn resolve(&self, id: &str) -> Option<&search::hybrid::RetrievedPassage> {
        let digits = id.strip_prefix('S')?;
        if digits.starts_with('0') {
            return None;
        }
        self.passages
            .get(digits.parse::<usize>().ok()?.checked_sub(1)?)
    }
}

fn unescape_source(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

fn exact_source_line<'a>(source: &'a str, line: &str) -> Option<&'a str> {
    if line.len() > 300
        || line.split_whitespace().take(6).count() < 6
        || !line.ends_with(['.', '?', '!'])
    {
        return None;
    }
    source.match_indices(line).find_map(|(start, actual)| {
        let prefix = source.get(..start)?;
        let suffix = source.get(start + actual.len()..)?;
        ((prefix.is_empty() || prefix.ends_with(char::is_whitespace))
            && (suffix.is_empty() || suffix.starts_with(char::is_whitespace)))
        .then_some(actual)
    })
}

fn signals_evidence_gap(claim: &str) -> bool {
    if claim.starts_with("> ") {
        return false;
    }
    let lower = claim.to_ascii_lowercase();
    [
        "does not provide information",
        "doesn't provide information",
        "does not specify",
        "doesn't specify",
        "not mentioned in",
        "not stated in",
        "not specified in",
        "cannot be determined from",
        "could not be verified",
        "insufficient evidence",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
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

fn without_markers(prose: &str) -> impl Iterator<Item = &str> {
    prose.split('[').enumerate().map(|(index, part)| {
        if index > 0
            && let Some((group, tail)) = part.split_once(']')
            && group.split(',').map(str::trim).all(is_numeric_marker)
        {
            tail
        } else {
            part
        }
    })
}

pub(crate) fn has_claim(prose: &str) -> bool {
    without_markers(prose).any(|text| text.chars().any(char::is_alphanumeric))
}

fn has_number(prose: &str) -> bool {
    without_markers(prose).any(|text| {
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

pub(crate) fn chat_claims(mut line: &str) -> impl Iterator<Item = &str> {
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

pub(crate) fn complete_quotation<'a>(source: &'a str, quote: &str) -> Option<&'a str> {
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

pub(crate) fn cited_statements(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().flat_map(chat_claims).flat_map(|sentence| {
        let end = trailing_citations(sentence).unwrap_or(sentence.len());
        sentence
            .split('[')
            .skip(1)
            .filter_map(|part| part.split_once(']'))
            .map(|(group, _)| group.split(',').map(str::trim))
            .filter(|markers| markers.clone().all(is_numeric_marker))
            .flatten()
            .map(move |marker| (&sentence[..end], marker))
    })
}

fn is_numeric_marker(id: &str) -> bool {
    id.strip_prefix('S')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Only normalize complete source markers in buffered model replies. Never transform
/// PDF text, numerical lists, link labels or arbitrary bracket contents.
fn chat_markers(mut text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    while let Some((pos, start)) = text.match_indices(['[', '【']).next() {
        let Some((prefix, rest)) = text.split_at_checked(pos) else {
            break;
        };
        out.push_str(prefix);
        let Some(body) = rest.strip_prefix(start) else {
            break;
        };
        let close = if start == "[" { ']' } else { '】' };
        // Limit lookahead even when a long reply contains unmatched brackets.
        if let Some((group, tail)) = body
            .split_at_checked(body.floor_char_boundary(96))
            .and_then(|(window, _)| window.find(close))
            .and_then(|i| body.split_at_checked(i))
            && let Some(tail) = tail.strip_prefix(close)
            && !tail.starts_with('(')
            && group
                .split(',')
                .all(|s| is_numeric_marker(s.trim_matches([' ', '\t'])))
        {
            if !out.is_empty() && !out.ends_with(char::is_whitespace) {
                out.push(' ');
            }
            out.push('[');
            for (n, id) in group.split(',').enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                out.push_str(id.trim());
            }
            out.push(']');
            text = tail;
        } else {
            out.push_str(start);
            text = body;
        }
    }
    out.push_str(text);
    out
}

#[cfg(test)]
mod replay;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusal_uses_the_question_language_and_scope() {
        for (question, count, expected) in [
            (
                "Chi phí huấn luyện là bao nhiêu?",
                1,
                "trong tài liệu đã chọn",
            ),
            ("Chi phí là gì?", 2, "các tài liệu đã chọn"),
            ("Có bằng chứng nào?", 0, "chủ đề này"),
            ("What was the cost?", 1, "the selected paper "),
            ("What was the cost?", 0, "this topic"),
        ] {
            let mut answer = ValidatedAnswer::not_found();
            answer.scope_refusal(question, count);
            assert!(answer.text.contains(expected), "{}", answer.text);
            assert!(answer.citations.is_empty());
        }
    }
    use domain::ids::PaperId;
    use search::hybrid::RetrievedPassage;

    #[test]
    fn grounding_answer_scope() -> Result<(), Box<dyn std::error::Error>> {
        #[derive(serde::Deserialize)]
        struct Cases {
            case: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            question: String,
            reply: String,
            #[serde(default)]
            bounds: bool,
            anchor: Option<String>,
            #[serde(default)]
            must_refuse: bool,
        }
        let cases: Cases = toml::from_str(include_str!(
            "../../../fixtures/grounding/answer-scope/cases.toml"
        ))?;
        let text = include_str!("../../../fixtures/grounding/answer-scope/sources/report.md");
        let hits = [RetrievedPassage {
            passage_id: PassageId::new(1),
            paper_id: PaperId::new(1),
            paper_title: "Report".into(),
            year: None,
            page_start: 1,
            page_end: 1,
            section: None,
            text: text.into(),
            char_start: 0,
            char_end: 200,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }];
        let bounds = [RetrievedPassage {
            text: include_str!("../../../fixtures/grounding/answer-scope/sources/bounds.md").into(),
            ..hits[0].clone()
        }];
        let pair = [
            hits[0].clone(),
            RetrievedPassage {
                passage_id: PassageId::new(2),
                text: "Robin Vale attended the meeting.".into(),
                ..hits[0].clone()
            },
        ];
        let (answer, _) = AnswerSources::new(&pair).validate_chat(
            "Answer: Robin Vale [S1, S2]",
            false,
            1,
            None,
            Some("Who is the chair?"),
        )?;
        assert_eq!(answer.outcome, Outcome::NotFound);
        assert!(answer.citations.is_empty());
        for case in cases.case {
            let sources = AnswerSources::new(if case.bounds { &bounds } else { &hits });
            let (answer, _) =
                sources.validate_chat(&case.reply, false, 1, None, Some(&case.question))?;
            if case.must_refuse {
                assert_eq!(answer.outcome, Outcome::NotFound, "{}", case.question);
                assert!(answer.citations.is_empty());
            } else {
                let anchor = case.anchor.ok_or("missing expected anchor")?;
                assert_eq!(answer.outcome, Outcome::Answered, "{}", case.question);
                assert!(
                    answer.citations.iter().any(|c| c.quote.contains(&anchor)),
                    "{}",
                    case.question
                );
                assert!(!answer.text.starts_with("No "));
            }
        }
        Ok(())
    }

    #[test]
    fn grounding_restores_the_complete_sentence_for_a_unique_result_span()
    -> Result<(), domain::error::AppError> {
        let result = "7.5/6.1 (accuracy/recall) on Forest and 4.2/5.4 on Lake";
        let sentence = format!("The margin between Cedar and Maple was {result}.");
        let reply = format!("Answer: {result} [S1]");
        let check = |text: &str, question: &str, draft: &str| {
            let hits = [RetrievedPassage {
                passage_id: PassageId::new(4),
                paper_id: PaperId::new(1),
                paper_title: "Results".into(),
                year: None,
                page_start: 3,
                page_end: 3,
                section: None,
                text: text.into(),
                char_start: 0,
                char_end: 300,
                score: 1.0,
                fts_rank: None,
                vector_rank: None,
                cosine: None,
            }];
            AnswerSources::new(&hits).validate_chat(draft, false, 1, None, Some(question))
        };
        let question = "What was the margin between Cedar and Maple?";
        let (answer, _) = check(
            &format!("Study results. {sentence} Further notes."),
            question,
            &reply,
        )?;
        assert_eq!(answer.text, format!("> {sentence} [S1]"));
        assert_eq!(answer.citations.first().map(|c| &c.quote), Some(&sentence));
        for (text, q, draft) in [
            (
                sentence.clone(),
                "What was the margin between Cedar and Pine?",
                reply.clone(),
            ),
            (format!("{sentence} {sentence}"), question, reply.clone()),
            (
                sentence.replace("was ", "was not "),
                question,
                reply.clone(),
            ),
            (sentence.replace("was ", "was 1"), question, reply.clone()),
            (
                sentence.clone(),
                "What percentage margin between Cedar and Maple?",
                reply.clone(),
            ),
            (sentence.clone(), question, reply.replace("4.2", "2.4")),
            (sentence.clone(), question, reply.replace("S1", "S3")),
            (
                sentence.clone(),
                question,
                reply.replace(" on Forest and 4.2/5.4 on Lake", ""),
            ),
            (
                sentence.clone(),
                question,
                reply.replace("7.5/6.1 (accuracy/recall) on Forest and ", ""),
            ),
        ] {
            assert_eq!(
                check(&text, q, &draft)?.0.outcome,
                Outcome::NotFound,
                "{q} {draft}"
            );
        }
        Ok(())
    }

    #[test]
    fn grounding_quantity_recovery() -> Result<(), domain::error::AppError> {
        let text = include_str!("../../../fixtures/grounding/quantity/sources/survey.md");
        let hits = [RetrievedPassage {
            passage_id: PassageId::new(8),
            paper_id: PaperId::new(9),
            paper_title: "Survey".into(),
            year: None,
            page_start: 3,
            page_end: 3,
            section: None,
            text: text.into(),
            char_start: 0,
            char_end: 200,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }];
        let sources = AnswerSources::new(&hits);
        let (answer, _) = sources.validate_chat(
            "Answer: 3,857 adult volunteers【S1】.",
            false,
            1,
            None,
            Some("How many adult volunteers did the Cedar survey enroll?"),
        )?;
        assert_eq!(answer.outcome, Outcome::Answered);
        let quote = "The Cedar survey enrolled 3857 adult volunteers from the northern district.";
        assert_eq!(answer.text, format!("> {quote} [S1]"));
        assert_eq!(answer.citations[0].quote, quote);
        assert_eq!(answer.citations[0].passage_id, Some(PassageId::new(8)));
        for (reply, question) in [
            (
                "Answer: 3857 adult volunteers [S1].",
                "How many adult volunteers did the Juniper survey enroll?",
            ),
            (
                "Answer: 3857 adult volunteers [S2].",
                "How many adult volunteers did the Cedar survey enroll?",
            ),
            (
                "Answer: 3857 adult volunteers [S1].",
                "What percentage of adult volunteers did the Cedar survey enroll?",
            ),
            (
                "Answer: 3857 adult volunteers [S1].",
                "How many more adult volunteers did the Cedar survey enroll?",
            ),
            (
                "Answer: 3857 adult volunteers [S1, S2].",
                "How many adult volunteers did the Cedar survey enroll?",
            ),
        ] {
            let (answer, _) = sources.validate_chat(reply, false, 1, None, Some(question))?;
            assert_eq!(answer.outcome, Outcome::NotFound, "{reply} {question}");
        }
        Ok(())
    }

    #[test]
    fn grounding_provider_marker_variants() -> Result<(), domain::error::AppError> {
        let hits = [RetrievedPassage {
            passage_id: PassageId::new(8),
            paper_id: PaperId::new(9),
            paper_title: "Survey".into(),
            year: None,
            page_start: 3,
            page_end: 3,
            section: None,
            text: "Cedar survey.".into(),
            char_start: 0,
            char_end: 13,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }];
        let sources = AnswerSources::new(&hits);
        for marker in ["【S1】", "[ S1 ]", "[S1]"] {
            let (answer, _) =
                sources.validate_chat(&format!("Cedar survey{marker}."), false, 1, None, None)?;
            assert_eq!(answer.text, "Cedar survey [S1].");
            assert_eq!(answer.citations.len(), 1);
        }
        for bad in [
            "Cedar used image captions and dictionaries【S1】.",
            "Cedar survey【S1】.\n> This alleged quotation does not exist.【S1】",
            "Cedar survey【S99】.",
            "Cedar survey [ S1 ](link).",
            "NOT_FOUND【S1】",
        ] {
            let (answer, _) = sources.validate_chat(bad, false, 1, None, None)?;
            assert_eq!(answer.outcome, Outcome::NotFound, "{bad}");
        }
        assert_eq!(
            chat_markers("See [1, 2] and [S2](url)."),
            "See [1, 2] and [S2](url)."
        );
        Ok(())
    }

    #[test]
    fn ordinary_numeric_claims_require_a_complete_verbatim_excerpt()
    -> Result<(), domain::error::AppError> {
        let sentence = "The survey included 530 participants across three regions.";
        let passages = [RetrievedPassage {
            passage_id: PassageId::new(1),
            paper_id: PaperId::new(1),
            paper_title: "Survey".into(),
            year: None,
            page_start: 2,
            page_end: 2,
            section: None,
            text: format!("Study design\n\n{sentence} Interviews took place in spring."),
            char_start: 0,
            char_end: 103,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }];
        let evidence = AnswerSources::new(&passages);
        let claim = "The survey included 530 participants across three regions";
        let (accepted, _) =
            evidence.validate_chat(&format!("Answer: {claim} [S1]."), false, 1, None, None)?;
        assert_eq!(accepted.outcome, Outcome::Answered);
        assert_eq!(
            accepted
                .citations
                .first()
                .map(|citation| citation.quote.as_str()),
            Some(sentence)
        );
        for rejected in [
            "The survey included 350 participants across three regions [S1].",
            "530 participants [S1].",
            "The survey included 530 participants across three regions [S2].",
            "The survey included 350 participants across three regions [S1]. Missing: [S1]",
        ] {
            assert_eq!(
                evidence
                    .validate_chat(rejected, false, 1, None, None)?
                    .0
                    .outcome,
                Outcome::NotFound
            );
        }
        Ok(())
    }
}
