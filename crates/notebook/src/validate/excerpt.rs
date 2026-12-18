//! Choose a display excerpt within the already checked passage.
//! This cannot admit a claim, add a marker or change the answer text.
use super::{AnswerSources, ValidatedAnswer, abbreviation, trailing_citations};
use std::collections::HashSet;

fn words(text: &str) -> HashSet<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            w.chars().count() >= 3
                && !matches!(
                    *w,
                    "the"
                        | "and"
                        | "for"
                        | "from"
                        | "what"
                        | "who"
                        | "how"
                        | "with"
                        | "which"
                        | "are"
                        | "was"
                        | "were"
                        | "has"
                        | "have"
                        | "can"
                        | "this"
                        | "that"
                        | "they"
                        | "their"
                        | "used"
                        | "using"
                        | "use"
                )
        })
        .collect()
}

pub(super) fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut start = 0;
    text.match_indices(['.', '!', '?', '\n'])
        .filter_map(move |(at, mark)| {
            let end = at + mark.len();
            let raw = text.get(start..end)?;
            if mark != "\n"
                && (text.get(end..)?.starts_with(|c: char| !c.is_whitespace()) || abbreviation(raw))
            {
                return None;
            }
            start = end;
            let candidate = raw.trim();
            (candidate.ends_with(['.', '!', '?']) && candidate.chars().take(301).count() <= 300)
                .then_some(candidate)
        })
}

fn select<'a>(
    source: &'a str,
    answer: &HashSet<&str>,
    question: &HashSet<&str>,
) -> Option<&'a str> {
    let mut best = (0, 0);
    let mut result = None;
    for sentence in sentences(source) {
        let lower = sentence.to_lowercase();
        let tokens = words(&lower);
        let score = (
            answer.intersection(&tokens).count(),
            question.intersection(&tokens).count(),
        );
        // Require distinctive answer terms. A repeated topic alone is not evidence.
        if ["not", "never", "without", "neither", "except", "unlike"]
            .iter()
            .any(|term| tokens.contains(term) != answer.contains(term))
            || score.0 < 2
            || score.0 * 2 < answer.len()
            || !answer
                .intersection(&tokens)
                .any(|term| !question.contains(term))
        {
            continue;
        }
        if score > best {
            best = score;
            result = Some(sentence);
        } else if score == best && result != Some(sentence) {
            result = None;
        }
    }
    result
}

pub(super) fn focus(sources: &AnswerSources<'_>, claim: &mut ValidatedAnswer, question: &str) {
    if claim.text.starts_with("> ") || claim.text.len() > 2048 || question.len() > 2048 {
        return;
    }
    let Some(end) = trailing_citations(&claim.text) else {
        return;
    };
    let prose = claim.text.get(..end).unwrap_or_default().to_lowercase();
    let query = question.to_lowercase();
    let answer = words(&prose);
    let query = words(&query);
    if answer.len() < 2 {
        return;
    }
    for citation in &mut claim.citations {
        let Some(p) = sources.resolve(&citation.marker) else {
            continue;
        };
        if p.text.len() > 32768 || p.text == citation.quote || !p.text.starts_with(&citation.quote)
        {
            continue;
        }
        if let Some(sentence) = select(&p.text, &answer, &query)
            && !citation.quote.contains(sentence)
        {
            sentence.clone_into(&mut citation.quote);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_ambiguous_matches_and_keeps_decimals_intact() {
        let question = words("which encoder");
        let answer = words("the red cedar encoder");
        let text = "We used the Red Cedar encoder. We discarded the Red Cedar encoder.";
        assert_eq!(select(text, &answer, &question), None);
        let text = "See Fig. 3.2 for the Red Cedar encoder. Next sentence.";
        assert_eq!(
            select(text, &answer, &question),
            Some("See Fig. 3.2 for the Red Cedar encoder.")
        );
        assert_eq!(select(text, &answer, &answer), None);
        assert_eq!(
            select("We did not use the Red Cedar encoder.", &answer, &question),
            None
        );
    }
}
