//! A comparison is only as complete as its group and compatible rows.
use super::{
    Decision, ValidatedAnswer,
    comparison::{decimal, metric},
    evidence::{Excerpt, Proposal, caption, propose},
};

struct Row<'a> {
    name: &'a str,
    scores: Vec<(&'a str, &'a str)>,
    parts: &'a [Excerpt<'a>],
}

fn rows<'a>(all: &'a [Excerpt<'a>], key: &str) -> Option<Vec<Row<'a>>> {
    let mut result: Vec<Row<'_>> = Vec::new();
    let mut identity = None;
    for parts in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
        let first = parts.first()?;
        if first.row_id.is_none() {
            continue;
        }
        let p = first.row;
        let Some((title, line)) = p.text.trim().split_once('\n') else {
            continue;
        };
        if caption(title).as_deref() != Some(key) {
            continue;
        }
        let mut fields = line.split(" | ").map(|field| field.split_once(": "));
        let (axis, name) = fields.next()??;
        let this = (p.paper_id, p.page_start, title, axis);
        if p.page_start != p.page_end
            || identity.replace(this).is_some_and(|prior| prior != this)
            || name.is_empty()
            || parts.len() > 10
            || result.len() >= 48
        {
            return None;
        }
        let scores = fields.collect::<Option<Vec<_>>>()?;
        if scores.is_empty()
            || scores.len() > 16
            || scores.iter().enumerate().any(|(i, (label, v))| {
                label.is_empty() || v.is_empty() || scores[..i].iter().any(|s| s.0 == *label)
            })
            || result
                .first()
                .is_some_and(|r| !r.scores.iter().map(|s| s.0).eq(scores.iter().map(|s| s.0)))
        {
            return None;
        }
        result.push(Row {
            name,
            scores,
            parts,
        });
    }
    Some(result)
}

// A printed caption can sit just above or below a compact, unstructured grid.
// Include the actual text in review without inferring a cell-to-header mapping.
fn linked_grid(all: &[Excerpt<'_>], key: &str) -> Option<Vec<usize>> {
    let mut anchors = all
        .iter()
        .enumerate()
        .filter(|(_, s)| s.row_id.is_none() && caption(s.text).as_deref() == Some(key));
    let Some((i, anchor)) = anchors.next() else {
        return Some(Vec::new());
    };
    if anchors.next().is_some() {
        return None;
    }
    let mut ids = vec![anchor.id];
    let nearby = |s: &Excerpt<'_>| {
        s.row.paper_id == anchor.row.paper_id
            && s.row.page_start == anchor.row.page_start
            && s.row.page_end == anchor.row.page_end
            && s.row_id.is_none()
            && caption(s.text).is_none()
    };
    let numeric = |s: &Excerpt<'_>| {
        nearby(s)
            && s.text
                .split_whitespace()
                .filter(|w| decimal(w.trim_end_matches('%')).is_some())
                .take(3)
                .count()
                == 3
    };
    for s in all[..i].iter().rev().take(2).take_while(|s| numeric(s)) {
        ids.push(s.id);
    }
    for s in all[i + 1..].iter().take(2).take_while(|s| numeric(s)) {
        ids.push(s.id);
    }
    if !anchor.text.ends_with('.')
        && let Some(next) = all.get(i + 1)
        && nearby(next)
        && next.text.starts_with(char::is_lowercase)
        && !ids.contains(&next.id)
    {
        ids.push(next.id);
    }
    Some(ids)
}

// Always validate reader-supplied IDs *before* exposing any additional peers.
pub(super) fn complete<'a>(
    question: &str,
    proposal: Proposal,
    all: &'a [Excerpt<'a>],
    partial: bool,
    data: &mut serde_json::Value,
) -> Option<Proposal> {
    let lower = format!("{} {}", question, proposal.claim).to_lowercase();
    let comparative = lower.split(|c: char| !c.is_alphanumeric()).any(|w| {
        matches!(
            w,
            "best"
                | "worst"
                | "highest"
                | "lowest"
                | "largest"
                | "smallest"
                | "outperforms"
                | "outperform"
                | "compare"
                | "better"
                | "worse"
                | "higher"
                | "lower"
                | "maximum"
                | "minimum"
                | "nhất"
                | "hơn"
        )
    });
    let proof = |id: usize| all.get(id.checked_sub(1)?);
    let mut keys = Vec::new();
    let mut ids = proposal.proof.clone();
    let mut include = |id| {
        if !ids.contains(&id) {
            ids.push(id);
        }
        (ids.len() <= 10).then_some(())
    };
    for &id in &proposal.proof {
        let e = proof(id)?;
        // A list cut at an excerpt boundary loses the category and earlier exceptions.
        if e.row_id.is_none()
            && e.text.contains("”,")
            && let Some(prev) = id.checked_sub(1).and_then(proof)
            && prev.row.passage_id == e.row.passage_id
            && prev.text.contains("”,")
            && !prev.text.ends_with(['.', ';'])
        {
            include(prev.id)?;
        }
        if !comparative {
            continue;
        }
        if e.row_id.is_some()
            && let Some(key) = caption(&e.row.text)
            && key.starts_with("table ")
            && !keys.contains(&key)
        {
            if partial {
                return None;
            }
            keys.push(key);
        } else if !partial
            && e.row_id.is_none()
            && all.first()?.row.paper_id == all.last()?.row.paper_id
        {
            let words = e.text.split_whitespace();
            for (kind, n) in words.clone().zip(words.skip(1)) {
                if kind.eq_ignore_ascii_case("table")
                    && let Some(key) = domain::dto::visual_caption_key(kind, n)
                    && !keys.contains(&key)
                {
                    if keys.len() >= 10 {
                        return None;
                    }
                    keys.push(key);
                }
            }
        }
    }
    for key in keys {
        let peers = rows(all, &key)?;
        if peers.is_empty() {
            for id in linked_grid(all, &key)? {
                include(id)?;
            }
        }
        for row in peers {
            for part in row.parts {
                include(part.id)?;
            }
        }
    }
    if ids == proposal.proof {
        return Some(proposal);
    }
    let cited = ids
        .iter()
        .map(|&id| proof(id))
        .collect::<Option<Vec<_>>>()?;
    let evidence = data.get_mut("evidence")?.as_array_mut()?;
    for item in &cited {
        if !evidence.iter().any(|v| v["id"] == item.id) {
            evidence.push(item.typed_data());
        }
    }
    propose(
        &Decision {
            action: "answer".into(),
            value: proposal.claim,
            ids,
        },
        &cited,
    )
    .ok()
}

pub(super) struct Role<'a> {
    key: String,
    title: Option<&'a str>,
    role: &'a str,
}

pub(super) fn request(lower: &str) -> Option<Role<'_>> {
    let (ask, format) = lower.split_once('?')?;
    if !format.trim().is_empty()
        && (!format.trim().starts_with("your answer should be ") || format.contains('?'))
    {
        return None;
    }
    let (scope, role) = if let Some((scope, rest)) = ask.split_once(", which ") {
        let role = rest
            .strip_suffix(" model performs the best")
            .or_else(|| rest.strip_suffix(" model performs best"))?;
        let scope = scope
            .strip_prefix("in table ")
            .or_else(|| scope.strip_prefix("in the experiment presented in table "))?;
        (scope, role)
    } else {
        let (scope, rest) = ask.strip_prefix("trong bảng ")?.split_once(", mô hình ")?;
        (scope, rest.strip_suffix(" nào tốt nhất")?)
    };
    if !matches!(role, "teacher" | "student") {
        return None;
    }
    let (number, title) = match scope.split_once(" of the paper ") {
        Some((n, t)) => (n, Some(t.strip_prefix('"')?.strip_suffix('"')?)),
        None => (scope, None),
    };
    Some(Role {
        key: domain::dto::visual_caption_key("table", number)?,
        title,
        role,
    })
}

fn normalized(s: &str) -> String {
    s.to_ascii_lowercase().replace([' ', '-'], "")
}

// Only an explicit role in the table discussion can admit a competing method.
fn members(words: &[&str], role: &str, rows: &[Row<'_>]) -> Option<(Vec<usize>, usize)> {
    let mut selected = Vec::new();
    let mut end = 0;
    for (i, word) in words.iter().enumerate() {
        if word.trim_end_matches([',', '.']) != role {
            continue;
        }
        let before = words.get(..i)?;
        let (name, suffix) =
            if before.ends_with(&["the", "same", "model", "as", "our"]) {
                let prev = before.get(..i.checked_sub(5)?)?;
                let pos = prev.windows(2).rposition(|p| p == ["we", "benchmark"])?;
                let statement = prev.get(pos + 2..)?;
                let boundary = statement
                    .iter()
                    .position(|s| matches!(*s, "against" | "on"))?;
                if !(1..=4).contains(&boundary)
                    || statement.contains(&"and")
                    || !statement.ends_with(&["using"])
                    || statement.iter().filter(|w| w.ends_with('.')).count() != 1
                {
                    return None;
                }
                (statement.get(..boundary)?.join(" "), false)
            } else if before.ends_with(&["as", "a"]) || before.ends_with(&["as", "our"]) {
                let prior = before.get(..i.checked_sub(2)?)?;
                let start = prior.iter().rposition(|w| matches!(*w, "using" | "use"))?;
                if prior.get(..start)?.last().is_some_and(|w| {
                    matches!(*w, "not" | "never" | "without" | "avoid" | "instead")
                }) {
                    return None;
                }
                let name = prior.get(start + 1..)?;
                if !(1..=4).contains(&name.len()) {
                    return None;
                }
                (name.join(" "), false)
            } else {
                let previous = *before.last()?;
                // A comparative adjective describes a role without naming another model.
                if matches!(
                    previous,
                    "stronger" | "weaker" | "larger" | "smaller" | "better"
                ) {
                    continue;
                }
                if !previous.contains('/') || !previous.contains(|c: char| c.is_ascii_digit()) {
                    return None;
                }
                (previous.to_owned(), true)
            };
        let name = normalized(&name);
        if name.is_empty() {
            return None;
        }
        let mut matches = rows.iter().enumerate().filter(|(_, r)| {
            normalized(r.name) == name
                || (suffix
                    && r.name
                        .split_once([' ', '-'])
                        .is_some_and(|(_, tail)| normalized(tail) == name))
        });
        let (index, _) = matches.next()?;
        if matches.next().is_some()
            || !rows
                .get(index)?
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" ./_-".contains(&b))
        {
            return None;
        }
        if !selected.contains(&index) {
            selected.push(index);
        }
        end = i;
    }
    (selected.len() >= 2).then_some((selected, end))
}

fn winner<'a>(rows: &[&Row<'a>]) -> Option<&'a str> {
    let first = rows.first()?;
    let mut best = None;
    let mut direction = None;
    let mut mixed = false;
    for (i, (header, _)) in first.scores.iter().enumerate() {
        let label = header.to_ascii_lowercase();
        let high = if label.ends_with('↑') {
            true
        } else if label.ends_with('↓') {
            false
        } else if let Some((_, high)) = metric(&label) {
            high
        } else if !mixed && (label == "average" || label.ends_with(" average")) {
            direction?
        } else if rows
            .iter()
            .all(|r| r.scores[i].1 == first.scores[i].1 && matches!(r.scores[i].1, "✓" | "✗"))
        {
            continue;
        } else {
            return None;
        };
        mixed |= direction.replace(high).is_some_and(|prior| prior != high);
        let mut scores = Vec::new();
        for row in rows {
            let value = row.scores.get(i)?.1;
            if value.ends_with('%') != first.scores[i].1.ends_with('%') {
                return None;
            }
            scores.push((decimal(value.strip_suffix('%').unwrap_or(value))?, row.name));
        }
        scores.sort_by_key(|s| s.0);
        if high {
            scores.reverse();
        }
        let [(score, name), (second, _), ..] = scores.as_slice() else {
            return None;
        };
        if score == second || best.replace(*name).is_some_and(|other| other != *name) {
            return None;
        }
    }
    best
}

pub(super) fn compare(query: Role<'_>, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let table = rows(all, &query.key)?;
    let source = table.first()?.parts.first()?.row;
    if query
        .title
        .is_some_and(|t| source.paper_title.to_lowercase() != t)
        || !matches!(
            source.text.split_once('\n')?.1.split_once(": ")?.0,
            "Method" | "Model"
        )
    {
        return None;
    }
    let page = source.page_start;
    let mut tokens = Vec::new();
    let mut last = 0_i64;
    for group in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
        let p = group.first()?.row;
        if p.page_start > page || p.page_end < page || group.first()?.row_id.is_some() {
            continue;
        }
        // Adjacent chunks can repeat the same printed role statement.
        let mut offset = 0;
        let skip = last.saturating_sub(p.char_start).max(0) as usize;
        for part in group {
            let start = offset + p.text.get(offset..)?.find(part.text)?;
            offset = start + part.text.len();
            let from = skip.saturating_sub(p.text.get(..start)?.chars().count());
            let text = part
                .text
                .chars()
                .skip(from)
                .collect::<String>()
                .to_ascii_lowercase();
            tokens.extend(text.split_whitespace().map(|w| (w.to_owned(), part)));
            if tokens.len() > 16000 {
                return None;
            }
        }
        last = last.max(p.char_end);
    }
    let words = tokens
        .iter()
        .map(|(word, _)| word.as_str())
        .collect::<Vec<_>>();
    let mut discussion = None;
    for (i, w) in words.windows(3).enumerate() {
        if w[0] != "in"
            || !matches!(w[1], "table" | "tab" | "tab.")
            || domain::dto::visual_caption_key("table", w[2]).as_ref() != Some(&query.key)
        {
            continue;
        }
        let tail = words.get(i + 3..)?;
        let stop = tail
            .iter()
            .position(|s| matches!(*s, "table" | "tab" | "tab."))
            .unwrap_or(tail.len());
        let context = tail.get(..stop)?;
        if !context
            .iter()
            .any(|s| s.trim_end_matches([',', '.']) == query.role)
        {
            continue;
        }
        if discussion.is_some() || context.len() > 300 {
            return None;
        }
        let (indices, end) = members(context, query.role, &table)?;
        discussion = Some((indices, tokens.get(i..=i + 3 + end)?));
    }
    let (indices, context) = discussion?;
    let peers = indices
        .iter()
        .map(|&index| table.get(index))
        .collect::<Option<Vec<_>>>()?;
    let value = winner(&peers)?;
    let mut visible = context.iter().map(|(_, e)| *e).collect::<Vec<_>>();
    visible.dedup_by_key(|e| e.id);
    for row in peers {
        visible.extend(row.parts);
    }
    let step = Decision {
        action: "answer".into(),
        value: value.into(),
        ids: visible.iter().map(|e| e.id).collect(),
    };
    Some(propose(&step, &visible).ok()?.answer)
}
