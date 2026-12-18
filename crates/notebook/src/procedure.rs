//! Verify counts for completed, explicitly numbered procedures in the retrieved text.

fn action_words(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

pub(crate) fn requested_action(question: &str) -> Option<Vec<String>> {
    if question.len() > 240 {
        return None;
    }
    let lower = question.trim().to_lowercase();
    let question = lower
        .strip_suffix("? write the answer in integer format.")
        .unwrap_or_else(|| lower.trim_end_matches('?'));
    let action = [
        "how many steps are needed to ",
        "how many steps are required to ",
        "how many steps are needed for ",
        "how many steps are required for ",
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
            return ((2..=24).contains(&count) && quote.chars().count() <= 300)
                .then_some(Procedure { count, quote });
        } else {
            return None;
        }
    }
    None
}

enum Start<'a> {
    Inline(&'a str, &'a str),
    Separate(&'a str, &'a str),
    Titled,
}

fn headings<'a>(text: &'a str, action: &[String]) -> impl Iterator<Item = Start<'a>> {
    let label = format!("to {}:", action.join(" "));
    let inline = text.char_indices().filter_map(move |(i, c)| {
        if !matches!(c, 'T' | 't') {
            return None;
        }
        let (before, rest) = text.split_at(i);
        let (title, body) = rest.split_at_checked(label.len())?;
        if !title.eq_ignore_ascii_case(&label) {
            return None;
        }
        let prefix = before.trim_end_matches([' ', '\t']);
        (prefix.is_empty() || prefix.ends_with(['.', '!', '?', '\n']))
            .then_some(Start::Inline(title, body))
    });
    let mut offset = 0;
    let standalone = text.split_inclusive("\n\n").filter_map(move |block| {
        offset += block.len();
        let line = block.trim();
        if line.len() <= 240 && same_action(line, action) {
            return Some(Start::Separate(line, text.get(offset..)?));
        }
        let (title, _) = title_and_steps(line)?;
        same_action(title, action).then_some(Start::Titled)
    });
    inline.chain(standalone)
}

pub(crate) fn matches(text: &str, action: &[String]) -> bool {
    headings(text, action).next().is_some()
}

pub(crate) fn read<'a>(text: &'a str, action: &[String]) -> Option<(u8, Vec<&'a str>)> {
    let mut candidates = headings(text, action);
    let first = candidates.next()?;
    if candidates.next().is_some() {
        return None;
    }
    match first {
        Start::Titled => {
            let found = complete_procedure(text, action, |header| {
                text.lines().any(|line| line.trim() == header)
            })?;
            Some((found.count, vec![found.quote]))
        }
        Start::Inline(title, body) => {
            let (steps, close) = cross_reference(body)?;
            labelled_steps(title, steps, close)
        }
        Start::Separate(title, body) => {
            let (verb, object) = action.split_first()?;
            let mut offset = 0;
            for block in body.split_inclusive("\n\n") {
                let line = block.trim();
                if line.len() <= 240
                    && line.starts_with(char::is_uppercase)
                    && !line.contains(['.', '!', '?'])
                    && let Some((other, target)) = action_words(line).split_first()
                    && other.ends_with("ing")
                    && other != verb
                    && target == object
                {
                    return labelled_steps(title, body.get(..offset)?, line);
                }
                offset += block.len();
            }
            None
        }
    }
}

fn cross_reference(body: &str) -> Option<(&str, &str)> {
    // A final cross-reference followed by a section heading closes the list.
    // An inline "See ..." alone could precede another step.
    let (steps, reference) = body.trim_start().split_once(" See ")?;
    let steps = steps.trim();
    let (link, after) = reference.split_once('.')?;
    let (_, page) = link.rsplit_once(" on page ")?;
    let (heading, next) = after.split_once("\n\n")?;
    let heading = if heading.trim().is_empty() {
        next.trim_start().lines().next()?
    } else {
        heading.trim()
    };
    if page.parse::<u32>().ok()? == 0
        || !heading.starts_with(char::is_uppercase)
        || heading.contains(['.', '!', '?'])
        || heading.len() > 120
    {
        return None;
    }
    Some((steps, reference.get(..=link.len())?))
}

// Check every marker, including "3.Turn" when extraction lost a space.
// A quote includes the original label and the first instruction. Extra
// explanation can span several paragraphs without becoming another step.
fn labelled_steps<'a>(
    title: &'a str,
    steps: &'a str,
    close: &'a str,
) -> Option<(u8, Vec<&'a str>)> {
    let steps = steps.trim();
    if !steps.ends_with(['.', '!', '?']) {
        return None;
    }
    let mut proof = vec![title];
    let mut count = 0_u8;
    for (at, ch) in steps.char_indices() {
        if !ch.is_ascii_digit() {
            continue;
        }
        let (prefix, rest) = steps.split_at(at);
        if !prefix.is_empty() && !prefix.ends_with(char::is_whitespace) {
            continue;
        }
        let digits = rest.find(|c: char| !c.is_ascii_digit())?;
        let (label, tail) = rest.split_at_checked(digits)?;
        let Some(after) = tail.strip_prefix(['.', ')']) else {
            if prefix.is_empty() || prefix.trim_end().ends_with(['.', '!', '?']) {
                return None;
            }
            continue;
        };
        let instruction = after.trim_start();
        count = count.checked_add(1)?;
        if count > 24
            || label.parse::<u8>().ok()? != count
            || !instruction.starts_with(char::is_uppercase)
            || (count == 1 && at != 0)
            || (at > 0 && !prefix.trim_end().ends_with(['.', '!', '?']))
        {
            return None;
        }
        let end = instruction.find(['.', '!', '?', '\n'])?;
        let length = rest.len() - instruction.len() + end + 1;
        proof.push(rest.get(..length)?.trim_end());
    }
    proof.push(close);
    (count >= 2).then_some((count, proof))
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
    fn rejects_continuations_and_incomplete_ordinals_after_an_apparent_end() {
        let action =
            requested_action("How many steps are required to fit the lens?").unwrap_or_default();
        let text = "To fit the lens: 1. Align. 2. Rotate. See the diagram on page 8.\n\nLens care";
        assert_eq!(read(text, &action).map(|(n, _)| n), Some(2));
        for broken in [
            text.replace("Lens care", "3. Lock."),
            text.replace("2. Rotate.", "2. Rotate. 3. lock."),
            text.replace("2. Rotate.", "2. Rotate. 2. Lock."),
            text.replace("2. Rotate.", "3. Rotate."),
            text.replace("page 8", "page unknown"),
        ] {
            assert!(read(&broken, &action).is_none());
        }
    }

    #[test]
    fn distinguishes_inline_steps_from_measurements_and_ambiguous_lists() {
        let question = "How many steps are required to connect the dock?";
        let action = requested_action(question).unwrap_or_default();
        let source = "Connecting the dock 1 Obtain a 5 V adapter. 2 Connect the dock.\n\nDisconnecting 1 Unplug the dock.";
        assert_eq!(read(source, &action).map(|(n, _)| n), Some(2));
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
