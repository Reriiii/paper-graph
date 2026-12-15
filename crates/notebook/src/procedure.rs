//! Verify counts for completed, explicitly numbered procedures in the retrieved text.

use crate::{prompt::AnswerSources, validate::ValidatedAnswer};

fn action_words(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn requested_action(question: &str) -> Option<Vec<String>> {
    if question.len() > 240 {
        return None;
    }
    let question = question.trim().trim_end_matches('?').to_lowercase();
    let action = [
        "how many steps are needed to ",
        "how many steps are required to ",
        "how many steps does it take to ",
    ]
    .iter()
    .find_map(|prefix| question.strip_prefix(prefix))?;
    if action.contains(['?', ';']) || action.contains(" and how ") {
        return None;
    }
    let words = action_words(action);
    (words.len() >= 3).then_some(words)
}

fn same_action(title: &str, action: &[String]) -> bool {
    let words = action_words(title);
    let (Some((heading, rest)), Some((verb, target))) = (words.split_first(), action.split_first())
    else {
        return false;
    };
    rest == target
        && (heading == verb
            || heading
                .strip_suffix("ing")
                .is_some_and(|stem| stem == verb || verb.strip_suffix('e') == Some(stem)))
}

fn step(line: &str) -> Option<(u8, &str)> {
    let (label, body) = line.split_once(char::is_whitespace)?;
    let label = label.trim_end_matches(['.', ')']);
    if label.is_empty() || !label.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let ordinal: u8 = label.parse().ok()?;
    let body = body.trim_start();
    (ordinal > 0 && body.starts_with(char::is_uppercase)).then_some((ordinal, body))
}

fn title_and_steps(line: &str) -> Option<(&str, &str)> {
    line.match_indices(' ').find_map(|(offset, _)| {
        let numbered = line.get(offset + 1..)?;
        step(numbered)?;
        Some((line.get(..offset)?, numbered))
    })
}

/// Read sequential markers and track the end of the first sentence for the final step.
fn numbered_block(line: &str, expected: u8) -> Option<(u8, usize)> {
    let (number, body) = step(line)?;
    if number != expected || !body.ends_with(['.', '!', '?']) {
        return None;
    }
    let mut last = number;
    let mut sentence_start = line.len() - body.len();
    let mut excerpt_end = line.len();
    let mut sentence_closed = false;
    for (offset, mark) in body
        .char_indices()
        .filter(|(_, mark)| matches!(mark, '.' | '!' | '?'))
    {
        let boundary = line.len() - body.len() + offset + mark.len_utf8();
        let tail = line.get(boundary..)?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            continue;
        }
        if !sentence_closed && boundary > sentence_start {
            excerpt_end = boundary;
            sentence_closed = true;
        }
        let remaining = tail.trim_start();
        if let Some((ordinal, text)) = step(remaining) {
            if ordinal != last.checked_add(1)? {
                return None;
            }
            last = ordinal;
            sentence_start = line.len() - text.len();
            sentence_closed = false;
        }
    }
    sentence_closed.then_some((last, excerpt_end))
}

#[derive(Debug, PartialEq, Eq)]
struct Procedure<'a> {
    offset: usize,
    count: u8,
    quote: &'a str,
}

fn complete_procedure<'a>(
    text: &'a str,
    action: &[String],
    repeated_header: impl Fn(&str) -> bool,
) -> Option<Procedure<'a>> {
    let mut offset = 0;
    let mut start = None;
    let mut end = 0;
    let mut count = 0_u8;
    for block in text.split("\n\n") {
        let line = block.trim();
        let line_offset = offset + block.len() - block.trim_start().len();
        offset += block.len() + 2;
        let titled = title_and_steps(line);
        if let Some((title, numbered)) = titled
            && same_action(title, action)
        {
            if start.is_some() {
                return None;
            }
            start = Some(line_offset);
            let (last, size) = numbered_block(numbered, 1)?;
            count = last;
            end = line_offset + line.len() - numbered.len() + size;
            continue;
        }
        let Some(start) = start else { continue };
        if line.is_empty() || line.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let next = count.checked_add(1)?;
        if let Some((title, numbered)) = titled
            && repeated_header(title)
        {
            let (last, size) = numbered_block(numbered, next)?;
            count = last;
            end = line_offset + line.len() - numbered.len() + size;
        } else if step(line).is_some() {
            let (last, size) = numbered_block(line, next)?;
            count = last;
            end = line_offset + size;
        } else if let Some((_, numbered)) = titled
            && step(numbered).is_some_and(|(number, _)| number == 1)
        {
            // The next titled list establishes a boundary independent of the chunk end.
            let quote = text.get(start..end)?;
            return ((2..=24).contains(&count) && quote.chars().count() <= 300).then_some(
                Procedure {
                    offset: start,
                    count,
                    quote,
                },
            );
        } else {
            return None;
        }
    }
    None
}

impl AnswerSources<'_> {
    pub(crate) fn procedure_step_count(
        &self,
        question: &str,
    ) -> Result<Option<ValidatedAnswer>, domain::error::AppError> {
        let Some(action) = requested_action(question) else {
            return Ok(None);
        };
        let mut candidates = self
            .passages
            .iter()
            .enumerate()
            .filter_map(|(index, passage)| {
                let procedure = complete_procedure(&passage.text, &action, |header| {
                    self.passages.iter().any(|other| {
                        other.paper_id == passage.paper_id
                            && other.text.lines().any(|line| line.trim() == header)
                    })
                })?;
                let chars = passage.text.get(..procedure.offset)?.chars().count();
                let origin = passage.char_start.checked_add(i64::try_from(chars).ok()?)?;
                Some((index + 1, passage.paper_id, origin, procedure))
            });
        let Some((marker, paper, origin, procedure)) = candidates.next() else {
            return Ok(None);
        };
        if candidates.any(|(_, other_paper, other_origin, other)| {
            other_paper != paper || other_origin != origin || other.count != procedure.count
        }) {
            return Ok(None);
        }
        let mut answer = self.validate(&format!("**{} steps** [S{marker}].", procedure.count))?;
        let [citation] = answer.citations.as_mut_slice() else {
            return Ok(None);
        };
        citation.quote = procedure.quote.to_owned();
        Ok(Some(answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_contiguous_steps_across_a_page_footer_and_repeated_header() {
        let text = "Configuring the side switch 1 Open Settings.\n\n8\n\nGetting Started 2 Choose the function. Confirm the new setting.\n\nCharging 1 Connect the charger.";
        let action = requested_action("How many steps are needed to configure the side switch?")
            .unwrap_or_default();
        let procedure = complete_procedure(text, &action, |header| header == "Getting Started");
        assert_eq!(procedure.as_ref().map(|result| result.count), Some(2));
        assert!(procedure.is_some_and(|result| result.quote.ends_with("2 Choose the function.")));
        assert!(complete_procedure(text, &action, |_| false).is_none());
        assert!(
            complete_procedure(&text.replace("Started 2", "Started 3"), &action, |_| true)
                .is_none()
        );
        let truncated = text.split("Charging").next().unwrap_or_default().trim_end();
        assert!(complete_procedure(truncated, &action, |_| true).is_none());
    }

    #[test]
    fn distinguishes_inline_steps_from_measurements_and_ambiguous_lists() {
        let question = "How many steps are required to connect the dock?";
        let action = requested_action(question).unwrap_or_default();
        let source = "Connecting the dock 1 Obtain a 5 V adapter. 2 Connect the dock.\n\nDisconnecting 1 Unplug the dock.";
        assert_eq!(
            complete_procedure(source, &action, |_| false).map(|result| result.count),
            Some(2)
        );
        assert!(
            complete_procedure(&source.replace("2 Connect", "4 Connect"), &action, |_| {
                false
            })
            .is_none()
        );
        assert!(requested_action("How many units are required to connect the dock?").is_none());
    }
}
