//! A short amount is a lookup hint only. Publish the original evidence, never
//! the model's paraphrase or an inferred unit.
use super::{AnswerSources, answer_label, is_numeric_marker};

impl AnswerSources<'_> {
    pub(super) fn quantity_quote(&self, question: &str, output: &str) -> Option<String> {
        if output.len() > 512 || question.len() > 512 {
            return None;
        }
        let mut lines = output.lines().map(str::trim).filter(|s| !s.is_empty());
        let first = lines.next()?;
        let extra = lines.next();
        if lines.next().is_some() {
            return None;
        }
        let answer = match answer_label(first) {
            Some((heading, answer)) if heading == "answer" => answer,
            None => first,
            _ => return None,
        };
        let answer = answer.trim().trim_end_matches('.');
        let (prose, marker) = if let Some(prefix) = answer.strip_prefix('[') {
            let (id, value) = prefix.split_once("] ")?;
            (value.trim(), id)
        } else {
            let (value, id) = answer.rsplit_once(" [")?;
            (value, id.strip_suffix(']')?)
        };
        if !is_numeric_marker(marker) || prose.contains(['[', ']', '>', '<']) {
            return None;
        }
        let source = self.resolve(marker)?;
        let quote = if super::scope::binary(prose)
            && question
                .trim()
                .to_ascii_lowercase()
                .starts_with("what percentage ")
            && !question.chars().any(char::is_numeric)
            && source.text.matches('%').count() == 1
        {
            // A bare binary reply supplies no value. Use only a single,
            // fully qualified percentage in the one explicitly cited passage.
            let token = source.text.split_whitespace().find(|s| s.contains('%'))?;
            find_sentence(question, token, &source.text)?
        } else {
            answer_label(first)?;
            find_sentence(question, prose, &source.text)
                .or_else(|| result_sentence(question, prose, &source.text))?
        };
        if let Some(extra) = extra {
            match answer_label(extra) {
                Some((label, note)) if label == "missing" => {
                    if note.contains(['[', ']', '%'])
                        || note.chars().any(char::is_numeric)
                        || note.contains(super::REFUSAL)
                    {
                        return None;
                    }
                }
                _ => {
                    // An explanation may corroborate a short value. Both lines must
                    // independently select the same complete sentence in one passage.
                    let explanation = match answer_label(extra) {
                        Some((label, text)) if label == "evidence" => text.trim(),
                        None => extra,
                        _ => return None,
                    };
                    let detail = explanation
                        .trim_end_matches('.')
                        .strip_suffix(&format!(" [{marker}]"))?
                        .trim_end_matches('.');
                    let query = question.trim().to_ascii_lowercase();
                    if detail.contains(['[', ']', '>', '<', '!', '?'])
                        || detail.contains(". ")
                        || quantity(prose).is_none()
                        || !(query.starts_with("how many ") || query.starts_with("what "))
                        || !detail.chars().any(char::is_alphabetic)
                        || find_sentence(question, detail, &source.text)? != quote
                    {
                        return None;
                    }
                }
            }
        }
        Some(format!("> {quote} [{marker}]"))
    }

    // Reject conflicting direct lookups even when the model happened to
    // quote one of them verbatim. Overlap can repeat the same value.
    pub(super) fn conflicting_values(&self, question: &str) -> bool {
        if question.len() > 512 {
            return false;
        }
        let query = question.trim().to_ascii_lowercase();
        if !query.starts_with("how many ") && !query.starts_with("what percentage ") {
            return false;
        }
        let mut value = None;
        for passage in self.passages {
            for sentence in super::excerpt::sentences(&passage.text) {
                let Some(word) = sentence
                    .split_whitespace()
                    .find(|s| s.chars().any(char::is_numeric))
                else {
                    continue;
                };
                let Some(amount) = quantity(word) else {
                    continue;
                };
                if find_sentence(question, word, sentence).is_some() {
                    if value.as_ref().is_some_and(|old| old != &amount) {
                        return true;
                    }
                    value = Some(amount);
                }
            }
        }
        false
    }
}

// Only accept unsigned decimal literals with unambiguous thousands grouping.
// Retain the percent sign. Converting to a float could lose precision or units.
fn quantity(token: &str) -> Option<String> {
    let token = token.trim_end_matches(['.', ',', ';']);
    let number = token.strip_suffix('%').unwrap_or(token);
    let (whole, fraction) = match number.split_once('.') {
        Some((integer, decimal)) if digits(decimal) => (integer, Some(decimal)),
        Some(_) => return None,
        None => (number, None),
    };
    let mut groups = whole.split(',');
    let first = groups.next()?;
    if !digits(first)
        || (whole.contains(',') && first.len() > 3)
        || !groups.all(|g| g.len() == 3 && digits(g))
    {
        return None;
    }
    let mut normalized = whole.replace(',', "");
    if let Some(decimal) = fraction {
        normalized.push('.');
        normalized.push_str(decimal);
    }
    if token.ends_with('%') {
        normalized.push('%');
    }
    Some(normalized)
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn anchors(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|s| {
        !s.is_empty()
            && !matches!(
                *s,
                "what"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "the"
                    | "of"
                    | "on"
                    | "in"
                    | "a"
                    | "an"
                    | "at"
                    | "for"
                    | "from"
                    | "how"
                    | "many"
                    | "much"
                    | "did"
                    | "does"
                    | "do"
                    | "to"
                    | "this"
                    | "that"
                    | "it"
                    | "its"
                    | "their"
                    | "has"
                    | "had"
                    | "have"
                    | "contains"
                    | "contain"
                    | "contained"
                    | "total"
                    | "size"
                    | "number"
                    | "percentage"
                    | "percent"
            )
    })
}

// A reader may copy the right-hand side of a result verbatim, including
// several labelled values. Restore the subject and relation from the source.
// This path cannot infer a calculation, reorder fields or splice two clauses.
fn result_sentence<'a>(question: &str, fragment: &str, source: &'a str) -> Option<&'a str> {
    let question = question.trim().to_ascii_lowercase();
    if !question.starts_with("what ")
        || question.contains(['<', '>', '=', '+', '/'])
        || question.contains("percent") && !fragment.contains('%')
        || fragment.contains(". ")
        || fragment.contains(['!', '?', ';'])
        || source.len() > 32_768
        || fragment.len() > 280
        || !fragment.starts_with(|c: char| c.is_ascii_digit())
        || !fragment.chars().any(char::is_alphabetic)
        || fragment
            .split_whitespace()
            .filter(|w| w.starts_with(|c: char| c.is_ascii_digit()))
            .count()
            < 2
    {
        return None;
    }
    let (prefix, after) = source.split_once(fragment)?;
    if after.contains(fragment) || !after.starts_with('.') {
        return None;
    }
    let (period, tail) = after.split_at_checked(1)?;
    if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
        return None;
    }
    let subject = prefix
        .rsplit_once(['.', '!', '?', '\n'])
        .map_or(prefix, |(_, part)| part)
        .trim_start();
    if ![" is ", " was ", " are ", " were "]
        .iter()
        .any(|verb| subject.ends_with(verb))
        || !subject.starts_with(char::is_uppercase)
        || subject.contains([':', ';', '|'])
    {
        return None;
    }
    let start = prefix.len().checked_sub(subject.len())?;
    let end = prefix
        .len()
        .checked_add(fragment.len())?
        .checked_add(period.len())?;
    let sentence = source.get(start..end)?;
    if sentence.len() > 300 || sentence.contains(['[', ']', '<', '>', '`', '|', '\n']) {
        return None;
    }
    let lower = sentence.to_ascii_lowercase();
    let words = lower
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>();
    if words.iter().any(|w| {
        matches!(
            *w,
            "not"
                | "no"
                | "neither"
                | "never"
                | "except"
                | "without"
                | "incorrect"
                | "hypothetical"
        )
    }) {
        return None;
    }
    // Require the requested measure in the subject itself. A coincidental
    // match in a dataset label or the numeric part is insufficient.
    let heading = subject.to_ascii_lowercase();
    let measure = anchors(&question).next()?;
    if !heading
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == measure)
    {
        return None;
    }
    for word in anchors(&question) {
        if matches!(
            word,
            "and" | "between" | "system" | "previous" | "ones" | "outperformed"
        ) {
            continue;
        }
        if !words.contains(&word) {
            return None;
        }
    }
    Some(sentence)
}

fn find_sentence<'a>(question: &str, prose: &str, source: &'a str) -> Option<&'a str> {
    if source.len() > 32_768 {
        return None;
    }
    let question = question.to_ascii_lowercase().replace("data set", "dataset");
    if question.contains(['+', '/', '=', '−'])
        || question.split_whitespace().any(|w| {
            matches!(
                w,
                "difference"
                    | "ratio"
                    | "between"
                    | "compare"
                    | "more"
                    | "less"
                    | "than"
                    | "sum"
                    | "both"
                    | "combined"
                    | "or"
                    | "and"
            )
        })
    {
        return None;
    }
    let prose = prose
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase()
        .replace("data set", "dataset");
    let mut tokens = prose
        .split_whitespace()
        .filter(|s| s.chars().any(char::is_numeric));
    let token = tokens.next()?;
    let target = quantity(token)?;
    if tokens.next().is_some() {
        return None;
    }
    let (before, after) = prose.split_once(token)?;
    let descriptors = anchors(before).chain(anchors(after)).collect::<Vec<_>>();
    let required = anchors(&question).collect::<Vec<_>>();
    if required.is_empty()
        || (question
            .split_whitespace()
            .any(|w| w.starts_with("percent"))
            && !target.ends_with('%'))
    {
        return None;
    }
    let mut found = None;
    let mut start = 0;
    for (pos, mark) in source.match_indices(['.', '!', '?', '\n']) {
        let end = pos + mark.len();
        if mark != "\n"
            && source
                .get(end..)
                .is_some_and(|rest| !rest.is_empty() && !rest.starts_with(char::is_whitespace))
        {
            continue;
        }
        let sentence = source.get(start..end)?.trim();
        let prefix = source.get(..start)?;
        start = end;
        if mark == "\n"
            || sentence.len() > 300
            || sentence.contains(['[', ']', '<', '>', '`', '|'])
            || sentence.split_whitespace().take(5).count() < 5
        {
            continue;
        }
        let mut numbers = sentence
            .split_whitespace()
            .filter(|s| s.chars().any(char::is_numeric));
        let Some(value) = numbers.next() else {
            continue;
        };
        if quantity(value).as_ref() != Some(&target) {
            continue;
        }
        let lower = sentence.to_ascii_lowercase().replace("data set", "dataset");
        let words = lower
            .split(|c: char| !c.is_alphanumeric())
            .collect::<Vec<_>>();
        if words.iter().any(|w| {
            matches!(
                *w,
                "not"
                    | "never"
                    | "no"
                    | "neither"
                    | "instead"
                    | "versus"
                    | "respectively"
                    | "vs"
                    | "except"
                    | "without"
                    | "only"
                    | "approximately"
                    | "about"
            )
        }) {
            continue;
        }
        let header = prefix
            .get(prefix.ceil_char_boundary(prefix.len().saturating_sub(160))..)?
            .to_ascii_lowercase()
            .replace("data set", "dataset");
        // A dataset size can be stated with "It contains..." after the dataset heading.
        let matches = |word: &&str| {
            words.contains(word)
                || (*word == "dataset" && header.split_whitespace().any(|w| w == "dataset"))
                || (word.len() >= 5
                    && words
                        .iter()
                        .any(|actual| actual.strip_suffix("ed") == Some(*word)))
        };
        if !required.iter().all(matches) || !descriptors.iter().all(matches) {
            continue;
        }
        // Multi-quantity sentences require an explicit noun phrase immediately
        // after the requested value. Never pluck one cell out of a row of numbers.
        if let Some(second) = numbers.next() {
            if target.ends_with('%')
                && numbers.next().is_none()
                && let Some(bound) = percentage_bound(&question)
                && bound.matches(&lower)
                && second.trim_end_matches(['.', ',']) == bound.value
            {
                if found.replace(sentence).is_some() {
                    return None;
                }
                continue;
            }
            let suffix = after.trim();
            let tail = lower.split_once(value)?.1.trim_start();
            if suffix.split_whitespace().count() < 2
                || words
                    .iter()
                    .any(|word| matches!(*word, "and" | "but" | "while" | "whereas" | "or"))
                || !tail.strip_prefix(suffix).is_some_and(|rest| {
                    matches!(
                        rest.split_whitespace().next(),
                        Some("from" | "across" | "in")
                    )
                })
            {
                continue;
            }
        }
        if found.replace(sentence).is_some() {
            return None;
        }
    }
    found
}

pub(super) struct Bound {
    operator: String,
    value: String,
    subject: Vec<String>,
}

pub(super) fn percentage_bound(question: &str) -> Option<Bound> {
    let lower = question.trim().trim_end_matches('?').to_ascii_lowercase();
    if question.len() > 512 || !lower.starts_with("what percentage of ") {
        return None;
    }
    let mut words = lower.split_whitespace().rev();
    let value = words.next()?;
    let operator = words.next()?;
    (digits(value)
        && matches!(operator, "under" | "over" | "below" | "above")
        && !words.clone().any(|w| w.chars().any(char::is_numeric)))
    .then(|| Bound {
        operator: operator.into(),
        value: value.into(),
        subject: words
            .filter(|w| {
                !matches!(
                    *w,
                    "what"
                        | "percentage"
                        | "of"
                        | "a"
                        | "the"
                        | "are"
                        | "were"
                        | "is"
                        | "was"
                        | "aged"
                )
            })
            .map(str::to_owned)
            .collect(),
    })
}

impl Bound {
    pub(super) fn matches(&self, evidence: &str) -> bool {
        let lower = evidence.to_ascii_lowercase();
        let mut previous = "";
        let mut found = false;
        for word in lower.split_whitespace() {
            let word = word.trim_end_matches(['.', ',', '!', '?']);
            if matches!(word, "not" | "never" | "no" | "except" | "or" | "and") {
                return false;
            }
            if previous == self.operator && word == self.value {
                found = true;
            }
            previous = word;
        }
        found
            && lower.matches('%').count() == 1
            && self.subject.iter().all(|term| {
                lower
                    .split_whitespace()
                    .any(|word| word.trim_matches(|c: char| !c.is_alphanumeric()) == term)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grounding_quantities_must_be_unique_and_qualified() {
        let question = "What percentage of Cedar volunteers returned?";
        let good = "In Cedar, 84.2% of volunteers returned.";
        assert_eq!(find_sentence(question, "84.2%", good), Some(good));
        for bad in [
            "In Juniper, 84.2% of volunteers returned.",
            "In Cedar, 184.2% of volunteers returned.",
            "In Cedar, 84.2 of volunteers returned.",
            "In Cedar, 84.2% of volunteers did not return.",
            "In Cedar, 84.2% of volunteers returned. In Cedar, 84.2% of volunteers returned.",
            "In Cedar, 84.2% of volunteers returned [S2].",
            "In Cedar, 84.2% of volunteers returned after 50 days.",
            "In Cedar, -84.2% of volunteers returned.",
        ] {
            assert_eq!(find_sentence(question, "84.2%", bad), None, "{bad}");
        }
        assert_eq!(quantity("38,57"), None);
        assert_eq!(quantity("3,857").as_deref(), Some("3857"));
        assert_eq!(quantity("3,857%").as_deref(), Some("3857%"));
        assert_eq!(quantity("1e3"), None);
        assert_eq!(
            find_sentence(
                "How many adult volunteers did Juniper enroll?",
                "3857 adult volunteers",
                "Cedar enrolled 3857 adult volunteers and Juniper enrolled 220 adult volunteers."
            ),
            None
        );
    }
}
