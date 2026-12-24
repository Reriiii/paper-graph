//! Check a closed set of named method columns in a single table.
//! Keep the caption, header, row and group label in the cited excerpts.
use super::{
    Decision, ValidatedAnswer,
    evidence::{Excerpt, caption, propose},
};

// A common scale allows exact ordering without rounding or accepting NaN.
pub(super) fn decimal(s: &str) -> Option<u128> {
    let (whole, frac) = match s.split_once('.') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (s, ""),
    };
    if whole.is_empty()
        || frac.len() > 12
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let units = whole.parse::<u128>().ok()?.checked_mul(1_000_000_000_000)?;
    let fraction = format!("{frac:0<12}").parse::<u128>().ok()?;
    units.checked_add(fraction)
}

pub(crate) fn maximum_difference<'a>(
    pairs: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    let mut best = 0;
    for (higher, lower) in pairs {
        best = best.max(decimal(higher)?.saturating_sub(decimal(lower)?));
    }
    if best == 0 {
        return None;
    }
    let scale = 1_000_000_000_000u128;
    let result = format!("{}.{:012}", best / scale, best % scale);
    Some(
        result
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned(),
    )
}

fn cells<'a>(mut words: &'a [&str], count: usize) -> Option<(Vec<u128>, &'a [&'a str])> {
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        let (value, rest) = words.split_first()?;
        values.push(decimal(value)?);
        words = rest;
        if let ["±", error, rest @ ..] = words {
            decimal(error)?;
            words = rest;
        }
    }
    Some((values, words))
}

pub(super) fn metric(caption: &str) -> Option<(&str, bool)> {
    let mut metrics = caption
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter_map(|m| match m {
            "mae" | "mse" | "rmse" | "wer" | "cer" => Some((m, false)),
            "accuracy" | "recall" | "precision" | "f1" | "bleu" => Some((m, true)),
            _ => None,
        });
    let first = metrics.next()?;
    metrics.next().is_none().then_some(first)
}

fn winner<'a>(caption: &str, row: &'a str, question: &str, choices: &str) -> Option<&'a str> {
    let title = caption.to_ascii_lowercase();
    let (metric, larger) = metric(&title)?;
    if !question
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w == metric)
    {
        return None;
    }
    let largest = question.contains("highest")
        || question.contains("largest")
        || question.contains("maximum");
    let smallest = question.contains("lowest")
        || question.contains("smallest")
        || question.contains("minimum");
    if largest && smallest
        || [
            " not ",
            " except ",
            "second",
            "third",
            "worst",
            "excluding",
            "difference",
            "change",
            "improvement",
            "explain",
            "why",
            "how much",
        ]
        .iter()
        .any(|term| question.contains(term))
    {
        return None;
    }
    let maximize = largest || (!smallest && larger);
    let (_, scope) = question.rsplit_once(" dataset ")?;
    let (group, selector) = scope.split_once(" with ")?;
    let (axis, level) = selector.split_once(' ')?;
    let names: Vec<_> = choices
        .trim_end_matches('.')
        .split([',', ' '])
        .filter(|s| !matches!(*s, "" | "and" | "or"))
        .collect();
    if !(2..=12).contains(&names.len()) || group.is_empty() || level.is_empty() {
        return None;
    }
    let tokens: Vec<_> = row.split_whitespace().collect();
    let (heading, body) = tokens.split_first()?;
    if !heading.eq_ignore_ascii_case(axis) {
        return None;
    }
    let (columns, body) = body.split_at_checked(names.len())?;
    for (i, col) in columns.iter().enumerate() {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(col))
            || columns[..i].iter().any(|n| n.eq_ignore_ascii_case(col))
            || !col
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return None;
        }
    }
    let group: Vec<_> = group.split_whitespace().collect();
    let group_at = |tokens: &[&str]| {
        tokens.get(..group.len()).is_some_and(|prefix| {
            prefix
                .iter()
                .zip(&group)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        })
    };
    if group.is_empty() || body.windows(group.len()).filter(|w| group_at(w)).count() != 1 {
        return None;
    }
    let leading = group_at(body);
    let body = if leading {
        body.get(group.len()..)?
    } else {
        body
    };
    let (label, body) = body.split_first()?;
    if !label.eq_ignore_ascii_case(level) {
        return None;
    }
    let (values, rest) = cells(body, columns.len())?;
    if leading {
        // A standalone row must end after the last complete cell.
        if !rest.is_empty() {
            return None;
        }
    } else {
        // Multirow PDF labels can be centered. Only bind the first row if
        // the group is a complete three-level cycle with a repeated axis.
        if !group_at(rest) {
            return None;
        }
        let (second, rest) = rest.get(group.len()..)?.split_first()?;
        let (_, rest) = cells(rest, columns.len())?;
        let (third, rest) = rest.split_first()?;
        let (_, rest) = cells(rest, columns.len())?;
        if [second, third]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(level) || !name.chars().all(char::is_alphabetic))
            || second.eq_ignore_ascii_case(third)
            || !rest.first()?.eq_ignore_ascii_case(level)
        {
            return None;
        }
        cells(rest.get(1..)?, columns.len())?;
    }
    let best = if maximize {
        values.iter().max()?
    } else {
        values.iter().min()?
    };
    let mut matching = columns.iter().zip(&values).filter(|(_, v)| *v == best);
    let (name, _) = matching.next()?;
    matching.next().is_none().then_some(*name)
}

// Extraction can repeat the same caption for every structured row. Select
// by both dimensions before comparing, and reject duplicate matching rows.
fn labelled<'a>(
    all: &'a [Excerpt<'_>],
    key: &str,
    ask: &str,
    choices: &str,
) -> Option<(&'a [Excerpt<'a>], String)> {
    let (_, scope) = ask.rsplit_once(" dataset ")?;
    let (group, selector) = scope.split_once(" with ")?;
    let (axis, level) = selector.split_once(' ')?;
    let mut found = None;
    // Table rows are isolated at ingestion. Reassemble only within one
    // passage, retaining each bounded quote for the saved citations.
    for parts in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
        let text = parts.first()?.row.text.trim();
        let Some((header, row)) = text.split_once('\n') else {
            continue;
        };
        if !row.contains(" | ") || caption(header).as_deref() != Some(key) {
            continue;
        }
        if text.chars().count() > 1200 || row.contains('\n') {
            return None;
        }
        let mut dataset = None;
        let mut dimension = None;
        let mut names = Vec::new();
        let mut values = Vec::new();
        for field in row.split(" | ") {
            let (name, value) = field.trim().split_once(": ")?;
            if name.eq_ignore_ascii_case("dataset") {
                if dataset.replace(value).is_some() {
                    return None;
                }
            } else if name.eq_ignore_ascii_case(axis) {
                if dimension.replace(value).is_some() {
                    return None;
                }
            } else {
                names.push(name);
                values.push(value);
            }
        }
        if !dataset?.eq_ignore_ascii_case(group) || !dimension?.eq_ignore_ascii_case(level) {
            continue;
        }
        if found.is_some()
            || names.iter().any(|n| n.split_whitespace().count() != 1)
            || values.iter().any(|v| decimal(v).is_none())
        {
            return None;
        }
        let flat = format!(
            "{axis} {} {group} {level} {}",
            names.join(" "),
            values.join(" ")
        );
        found = Some((parts, winner(header, &flat, ask, choices)?.to_owned()));
    }
    found
}

fn number(word: &str) -> Option<usize> {
    [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ]
    .iter()
    .position(|s| *s == word)
    .or_else(|| word.parse().ok())
}

pub(super) struct Group<'a> {
    count: usize,
    label: String,
    order: Option<(&'a str, bool)>,
    key: String,
    dataset: &'a str,
}

pub(super) fn group(lower: &str) -> Option<Group<'_>> {
    let (ask, format) = lower.split_once('?')?;
    if format.contains('?')
        || !(format.trim().is_empty()
            || format.trim().starts_with("your answer should be ")
            || format.trim().trim_end_matches('.') == "chỉ trả lời tên phương pháp")
    {
        return None;
    }
    let (table, names, dataset, order) = if let Some(rest) = ask.strip_prefix("trong bảng ") {
        let (table, rest) = rest.split_once(", xét riêng ")?;
        let (names, rest) = rest.split_once(", phương pháp nào có ")?;
        let (measure, rest) = rest.split_once(' ')?;
        let (direction, dataset) = rest.split_once(" trên ")?;
        let high = match direction {
            "thấp nhất" => false,
            "cao nhất" => true,
            _ => return None,
        };
        (table, names, dataset, Some((measure, high)))
    } else if let Some(rest) = ask.strip_prefix("in table ") {
        let (table, rest) = rest.split_once(", which of the ")?;
        let (names, rest) = rest.split_once(" has the ")?;
        let (direction, rest) = rest.split_once(' ')?;
        let (measure, dataset) = rest.split_once(" on ")?;
        let high = match direction {
            "lowest" | "smallest" => false,
            "highest" | "largest" => true,
            _ => return None,
        };
        (table, names, dataset, Some((measure, high)))
    } else {
        let (scope, dataset) = ask
            .strip_prefix("among ")
            .and_then(|s| s.split_once(", which performs best on "))
            .or_else(|| {
                ask.strip_prefix("which of the ")?
                    .split_once(" performs best on ")
            })?;
        let (names, table) = scope.split_once(" in table ")?;
        (table, names, dataset, None)
    };
    let (n, label) = names.split_once(' ')?;
    let count = match n {
        "hai" => 2,
        "ba" => 3,
        "bốn" => 4,
        "năm" => 5,
        _ => number(n)?,
    };
    let label = if let Some(name) = label.strip_prefix("phương pháp ") {
        format!("{name} baselines")
    } else {
        label.to_owned()
    };
    if !(2..=10).contains(&count)
        || ![" baselines", " models", " methods"]
            .iter()
            .any(|s| label.ends_with(s))
        || dataset.is_empty()
    {
        return None;
    }
    Some(Group {
        count,
        label,
        order,
        key: format!("table {}", number(table)?),
        dataset,
    })
}

pub(super) struct Rank<'a> {
    axis: &'a str,
    family: &'a str,
    variant: &'a str,
    condition: &'a str,
    position: usize,
    high: bool,
    measure: &'a str,
}

pub(super) fn rank_request(lower: &str) -> Option<Rank<'_>> {
    let (q, tail) = lower.split_once('?')?;
    if tail.contains('?')
        || !(tail.trim().is_empty() || tail.trim().starts_with("your answer should be "))
    {
        return None;
    }
    let (axis, rest) = q.strip_prefix("on which ")?.split_once(" does ")?;
    let (model, rest) = rest.split_once(" with ")?;
    let (family, variant) = model.rsplit_once(' ')?;
    let (condition, rest) = rest
        .split_once(" reach its ")
        .or_else(|| rest.split_once(" reaches its "))?;
    let (position, rest) = match rest.split_once(' ')? {
        ("second", v) => (1, v),
        ("third", v) => (2, v),
        _ => (0, rest),
    };
    let (direction, measure) = rest.split_once(' ')?;
    let high = match direction {
        "highest" => true,
        "lowest" => false,
        _ => return None,
    };
    if [axis, family, variant, condition, measure]
        .iter()
        .any(|v| v.trim().is_empty())
    {
        return None;
    }
    Some(Rank {
        axis,
        family,
        variant,
        condition,
        position,
        high,
        measure,
    })
}

// A printed caption must explain both the shaded variant and the requested column.
pub(super) fn rank_row(query: Rank<'_>, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let mut found = None;
    for parts in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
        let p = parts.first()?.row;
        if p.section.as_deref() != Some(domain::dto::TABLE_ROW_SECTION) {
            continue;
        }
        let Some((title, line)) = p.text.split_once('\n') else {
            continue;
        };
        let title = title.to_ascii_lowercase().replace(['‘', '’', '\''], "");
        let mut fields = line.split(" | ");
        let Some((axis, column)) = fields.next()?.split_once(": ") else {
            continue;
        };
        let Some((fill, name)) = column.split_once(' ') else {
            continue;
        };
        let style = match fill {
            "Filled" => "gray-filled",
            "Unfilled" => "unfilled",
            _ => continue,
        };
        if !axis.trim_end_matches('s').eq_ignore_ascii_case(query.axis)
            || !title.contains(&format!(" {} {} ", query.family, query.measure))
            || !title.contains(&format!(" {} model is {style}", query.variant))
            || !title.contains(&format!(
                " {} represents {}.",
                name.to_ascii_lowercase(),
                query.condition
            ))
        {
            continue;
        }
        if found.is_some() {
            return Some(ValidatedAnswer::not_found());
        }
        let checked = || {
            let mut scores = Vec::new();
            for field in fields {
                let (label, v) = field.split_once(": ")?;
                if label.is_empty()
                    || !label
                        .chars()
                        .all(|c| c.is_alphanumeric() || " -_".contains(c))
                    || scores.iter().any(|(_, l)| *l == label)
                {
                    return None;
                }
                scores.push((decimal(v)?, label));
            }
            let count = scores.len().to_string();
            let words = title.split_whitespace();
            if !words.clone().zip(words.skip(1)).any(|(n, label)| {
                n == count
                    && label
                        .trim_end_matches(['.', ',', ':'])
                        .eq_ignore_ascii_case(axis)
            }) {
                return None;
            }
            scores.sort_by_key(|t| t.0);
            if query.high {
                scores.reverse();
            }
            let (value, label) = scores.get(query.position)?;
            if scores.iter().filter(|(v, _)| v == value).count() != 1 {
                return None;
            }
            let visible = parts.iter().collect::<Vec<_>>();
            let step = Decision {
                action: "answer".into(),
                value: (*label).into(),
                ids: parts.iter().map(|e| e.id).collect(),
            };
            Some(propose(&step, &visible).ok()?.answer)
        };
        found = Some(checked().unwrap_or_else(ValidatedAnswer::not_found));
    }
    found
}

// The comparison set comes from a parenthesized definition in the paper.
// A lower score from a method outside that group is not a candidate.
pub(super) fn compare_group(query: Group<'_>, all: &[Excerpt<'_>]) -> ValidatedAnswer {
    let verify = || {
        let mut definition = None;
        let mut selected = None;
        let needle = format!("{} (", query.label);
        for parts in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
            let text = parts.first()?.row.text.trim();
            let lower = text.to_ascii_lowercase();
            for (offset, _) in lower.match_indices(&needle) {
                if offset > 0
                    && lower
                        .get(..offset)?
                        .ends_with(|c: char| c.is_alphanumeric() || c == '-')
                {
                    continue;
                }
                let (list, _) = text.get(offset + needle.len()..)?.split_once(')')?;
                let names = list
                    .split(',')
                    .map(|s| s.trim().trim_start_matches("and "))
                    .collect::<Vec<_>>();
                if names.len() != query.count
                    || names
                        .iter()
                        .enumerate()
                        .any(|(i, name)| name.is_empty() || names.iter().take(i).any(|n| n == name))
                {
                    continue;
                }
                if let Some((prev, _)) = &definition
                    && *prev != names
                {
                    return None;
                }
                let mut proof = Vec::new();
                let mut cursor = 0;
                let end = offset + needle.len() + list.len() + 1;
                for part in parts {
                    let start = cursor + text.get(cursor..)?.find(part.text)?;
                    cursor = start + part.text.len();
                    if cursor > offset && start < end {
                        proof.push(part);
                    }
                }
                if proof.is_empty() {
                    return None;
                }
                definition = Some((names, proof));
            }
            let Some((title, line)) = text.split_once('\n') else {
                continue;
            };
            if caption(title).as_ref() != Some(&query.key) || !line.contains(" | ") {
                continue;
            }
            let mut fields = line.split(" | ");
            let (axis, dataset) = fields.next()?.split_once(": ")?;
            if !["method", "dataset", "model", "task", "system", "benchmark"]
                .contains(&axis.to_ascii_lowercase().as_str())
                || !dataset.eq_ignore_ascii_case(query.dataset)
            {
                continue;
            }
            if selected.replace((title, fields, parts)).is_some() {
                return None;
            }
        }
        let (names, definition) = definition?;
        let (title, fields, row) = selected?;
        let title = title.to_ascii_lowercase();
        let (measure, best_high) = metric(&title)?;
        let larger = match query.order {
            Some((requested, high)) if requested == measure => high,
            Some(_) => return None,
            None => best_high,
        };
        let mut scores: Vec<(u128, &str)> = Vec::new();
        for field in fields {
            let (name, value) = field.split_once(": ")?;
            if names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
                if scores
                    .iter()
                    .any(|(_, prev)| name.eq_ignore_ascii_case(prev))
                {
                    return None;
                }
                scores.push((decimal(value)?, name));
            }
        }
        if scores.len() != query.count {
            return None;
        }
        scores.sort_by_key(|(v, _)| *v);
        if larger {
            scores.reverse();
        }
        let [(best, name), (next, _), ..] = scores.as_slice() else {
            return None;
        };
        if best == next
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        {
            return None;
        }
        let visible: Vec<_> = definition.into_iter().chain(row).collect();
        let step = Decision {
            action: "answer".into(),
            value: (*name).to_owned(),
            ids: visible.iter().map(|s| s.id).collect(),
        };
        Some(propose(&step, &visible).ok()?.answer)
    };
    verify().unwrap_or_else(ValidatedAnswer::not_found)
}

// None leaves ordinary prose questions on their reviewed path. Once a
// supported comparison is recognized, never guess through an ambiguous row.
pub(super) fn parse(lower: &str) -> Option<(&str, &str)> {
    let (ask, format) = lower.split_once('?')?;
    let choices = format.split_once("one of ").map(|(_, s)| s).or_else(|| {
        ask.strip_prefix("among ")?
            .split_once(", which ")
            .map(|(s, _)| s)
    })?;
    if !ask.contains("table ")
        || !ask.contains("which ")
        || !ask.contains(" dataset ")
        || !ask.contains(" with ")
        || ![
            "better", "best", "lowest", "highest", "largest", "smallest", "minimum", "maximum",
        ]
        .iter()
        .any(|key| ask.contains(key))
    {
        return None;
    }
    if format.contains('?') {
        return None;
    }
    Some((ask, choices))
}

pub(super) fn compare(ask: &str, choices: &str, all: &[Excerpt<'_>]) -> ValidatedAnswer {
    let verify = || {
        let words = ask.split_whitespace();
        let mut labels = words
            .clone()
            .zip(words.skip(1))
            .filter_map(|(k, n)| domain::dto::visual_caption_key(k, n));
        let key = labels.next()?;
        if labels.next().is_some() || !key.starts_with("table ") {
            return None;
        }
        if let Some((parts, value)) = labelled(all, &key, ask, choices) {
            let step = Decision {
                action: "answer".into(),
                value,
                ids: parts.iter().map(|part| part.id).collect(),
            };
            return Some(
                propose(&step, &parts.iter().collect::<Vec<_>>())
                    .ok()?
                    .answer,
            );
        }
        let mut candidates = all
            .iter()
            .enumerate()
            .filter(|(_, e)| caption(e.text).as_deref() == Some(&key));
        let (index, header) = candidates.next()?;
        if candidates.next().is_some() || header.row.text.contains(" | ") {
            return None;
        }
        let data = all.get(index + 1)?;
        if !header
            .text
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("table ")
            || data.row.page_start > header.row.page_end
            || data.row.paper_id != header.row.paper_id
        {
            return None;
        }
        let name = winner(header.text, data.text, ask, choices)?;
        let step = Decision {
            action: "answer".into(),
            value: name.to_owned(),
            ids: vec![header.id, data.id],
        };
        Some(propose(&step, &[header, data]).ok()?.answer)
    };
    verify().unwrap_or_else(ValidatedAnswer::not_found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_exact_values_in_header_order_and_rejects_other_scopes() {
        let ask = "which model has the best accuracy for dataset lake with split test";
        let caption = "Table 3: Accuracy";
        let cells = "Split Oak Elm Lake Test 0.701 0.702";
        let run = |ask: &str, choices: &str| winner(caption, cells, ask, choices);
        assert_eq!(run(ask, "elm or oak"), Some("Elm"));
        assert_eq!(
            run(&ask.replace("best", "lowest"), "oak and elm"),
            Some("Oak")
        );
        assert_eq!(run(ask, "oak and maple"), None);
        assert_eq!(run(&ask.replace("lake", "hill"), "oak and elm"), None);
        assert_eq!(run(&ask.replace("test", "train"), "oak and elm"), None);
        assert_eq!(
            run(&ask.replace("best", "second best"), "oak and elm"),
            None
        );
        assert_eq!(run(&ask.replace("accuracy", "mae"), "oak and elm"), None);
        for invalid in [
            "1.2.3",
            "-0.4",
            "NaN",
            "0.7020",
            "1e308",
            "99999999999999999999999999999999999",
            "0.2 ±",
        ] {
            assert!(winner(caption, &cells.replace("0.701", invalid), ask, "oak elm").is_none());
        }
    }
}
