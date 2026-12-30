//! A comparison is only as complete as its group and compatible rows.
use super::{
    Decision, ValidatedAnswer,
    comparison::{decimal, metric},
    evidence::{Excerpt, Proposal, caption, propose},
};

struct Row<'a> {
    axis: &'a str,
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
            if first.row.section.as_deref() == Some(domain::dto::TABLE_ROW_SECTION)
                && caption(&first.row.text).as_deref() == Some(key)
            {
                return None;
            }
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
            || name.trim().is_empty()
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
            axis,
            name,
            scores,
            parts,
        });
    }
    Some(result)
}

pub(super) struct Cell<'a> {
    key: String,
    metric: &'a str,
    row: &'a str,
}

pub(super) fn cell_request(lower: &str) -> Option<Cell<'_>> {
    let q = lower.trim_end_matches('?');
    let (number, metric, row) = if let Some(rest) = q.strip_prefix("in table ") {
        let (number, rest) = rest.split_once(", what is ")?;
        let (metric, row) = rest.split_once(" for ")?;
        (number, metric.strip_prefix("the ").unwrap_or(metric), row)
    } else {
        let (number, rest) = q.strip_prefix("trong bảng ")?.split_once(", ")?;
        let (metric, row) = rest.strip_suffix(" là bao nhiêu")?.split_once(" của ")?;
        (number, metric, row)
    };
    Some(Cell {
        key: domain::dto::visual_caption_key("table", number)?,
        metric,
        row,
    })
}

fn header(label: &str) -> &str {
    label.trim_end_matches(['↑', '↓']).trim()
}

pub(super) fn cell(query: &Cell<'_>, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let table = rows(all, &query.key)?;
    let mut matches = table
        .iter()
        .filter(|row| row.name.trim().to_lowercase() == query.row);
    let row = matches.next()?;
    let mut cells = row
        .scores
        .iter()
        .filter(|(name, _)| header(name).to_lowercase() == query.metric);
    let (_, value) = cells.next()?;
    if matches.next().is_some() || cells.next().is_some() {
        return None;
    }
    let number = value.strip_suffix('%').unwrap_or(value);
    decimal(number.strip_prefix(['-', '−', '+']).unwrap_or(number))?;
    let visible: Vec<_> = row.parts.iter().collect();
    let step = Decision {
        action: "answer".into(),
        value: (*value).into(),
        ids: visible.iter().map(|e| e.id).collect(),
    };
    Some(propose(&step, &visible).ok()?.answer)
}

// A generic metric such as ROUGE can refer to several columns. Show rows
// together with their headers, leaving interpretation to the reviewed path.
pub(super) fn prefer_metric<'a>(
    question: &str,
    all: &'a [Excerpt<'a>],
    visible: &mut Vec<&'a Excerpt<'a>>,
) {
    let q = question.to_lowercase();
    if q.contains("table ") || q.contains("bảng ") {
        return;
    }
    let terms: Vec<_> = search::hybrid::query_terms(&q)
        .filter(|w| w.len() >= 3)
        .collect();
    let leads: Vec<_> = all
        .iter()
        .filter(|e| {
            if e.row_id != Some(e.id) {
                return false;
            }
            let Some((caption, line)) = e.row.text.trim().split_once('\n') else {
                return false;
            };
            caption.to_lowercase().starts_with("table ")
                && line.split(" | ").skip(1).any(|field| {
                    let Some((label, _)) = field.split_once(": ") else {
                        return false;
                    };
                    let label = header(label).to_lowercase();
                    let base = label
                        .split_once('-')
                        .map_or(label.as_str(), |(name, _)| name);
                    terms.contains(&base)
                })
        })
        .take(6)
        .collect();
    visible.retain(|e| !leads.iter().any(|lead| e.row_id == lead.row_id));
    visible.splice(..0, leads);
}

pub(super) struct Column<'a> {
    key: String,
    axis: &'a str,
    measure: &'a str,
    high: bool,
}

pub(super) fn column(question: &str) -> Option<Column<'_>> {
    let q = question.trim_end_matches('?');
    let (number, axis, measure, high) = if let Some(rest) = q.strip_prefix("trong bảng ") {
        let (number, rest) = rest.split_once(", ")?;
        let (name, rest) = rest.split_once(" nào có ")?;
        let axis = match name {
            "phương pháp" => "method",
            "mô hình" => "model",
            "tập dữ liệu" => "dataset",
            _ => return None,
        };
        let (measure, high) = rest
            .strip_suffix(" cao nhất")
            .map(|m| (m, true))
            .or_else(|| rest.strip_suffix(" thấp nhất").map(|m| (m, false)))?;
        (number, axis, measure, high)
    } else {
        let (subject, rest) = q.split_once(" has the ")?;
        let (number, axis) = if let Some(rest) = subject.strip_prefix("in table ") {
            rest.split_once(", which ")?
        } else {
            let (axis, number) = subject.strip_prefix("which ")?.split_once(" in table ")?;
            (number, axis)
        };
        let (direction, measure) = rest.split_once(' ')?;
        (
            number,
            axis,
            measure,
            match direction {
                "highest" | "largest" => true,
                "lowest" | "smallest" => false,
                _ => return None,
            },
        )
    };
    // "Which of the three …" names a subset, not an axis in the table.
    if axis.starts_with("of ") || axis.is_empty() || measure.is_empty() || measure.contains('?') {
        return None;
    }
    Some(Column {
        key: domain::dto::visual_caption_key("table", number)?,
        axis,
        measure,
        high,
    })
}

// Rank the named column, never a proxy metric or a substring of another header.
pub(super) fn rank(query: &Column<'_>, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let table = rows(all, &query.key)?;
    let first = table.first()?;
    if !first.axis.eq_ignore_ascii_case(query.axis) {
        return None;
    }
    let mut columns = first
        .scores
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| header(name).eq_ignore_ascii_case(query.measure));
    let (index, (_, example)) = columns.next()?;
    if columns.next().is_some() {
        return None;
    }
    let mut ranked = Vec::new();
    // Role-based comparisons check uniqueness only for the requested members.
    // This ranking covers every row in the named column.
    for (i, row) in table.iter().enumerate() {
        let value = row.scores.get(index)?.1;
        if value.ends_with('%') != example.ends_with('%')
            || table
                .iter()
                .take(i)
                .any(|r| r.name.trim().eq_ignore_ascii_case(row.name.trim()))
            || row.name.len() > 100
            || !row
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || " -_./()+".contains(c))
        {
            return None;
        }
        let number = value.strip_suffix('%').unwrap_or(value);
        let magnitude = decimal(number.strip_prefix(['-', '−']).unwrap_or(number))?;
        let signed = i128::try_from(magnitude).ok()?;
        ranked.push((
            if number.starts_with(['-', '−']) {
                -signed
            } else {
                signed
            },
            row,
        ));
    }
    ranked.sort_by_key(|(value, _)| *value);
    if query.high {
        ranked.reverse();
    }
    let [(best, winner), (next, _), ..] = ranked.as_slice() else {
        return None;
    };
    if best == next {
        return None;
    }
    let visible = ranked
        .iter()
        .flat_map(|(_, row)| row.parts)
        .collect::<Vec<_>>();
    let step = Decision {
        action: "answer".into(),
        value: winner.name.to_owned(),
        ids: visible.iter().map(|e| e.id).collect(),
    };
    Some(propose(&step, &visible).ok()?.answer)
}

pub(super) fn gain_unit(question: &str) -> Option<&str> {
    let (body, tail) = question.split_once('?').unwrap_or((question, ""));
    if !tail.is_empty()
        && (!tail.trim().starts_with("your answer should be ") || tail.contains('?'))
    {
        return None;
    }
    let request = body.strip_prefix("what is the ")?;
    let request = request
        .strip_prefix("maximum gain ")
        .or_else(|| request.strip_prefix("largest improvement "))?;
    let request = request.strip_prefix("obtained ").unwrap_or(request);
    let unit = request
        .strip_prefix("by adding more ")
        .or_else(|| request.strip_prefix("from more "))?;
    let (unit, scope) = unit.split_once(' ')?;
    (unit.chars().all(char::is_alphabetic)
        && matches!(
            scope,
            "in all the datasets tested"
                | "across all datasets"
                | "across datasets"
                | "over all datasets"
        ))
    .then_some(unit)
}

// Only reconstructed panels carry a checked total. Require every row before taking a maximum.
pub(super) fn maximum_gain(unit: &str, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let count = |s: &str| {
        let (n, word) = s.split_once(' ')?;
        word.eq_ignore_ascii_case(unit)
            .then_some(n.parse::<u32>().ok()?)
    };
    let mut key = None;
    for e in all.iter().filter(|e| {
        e.row.section.as_deref() == Some(domain::dto::TABLE_ROW_SECTION) && e.row_id == Some(e.id)
    }) {
        let Some((_, line)) = e.row.text.split_once('\n') else {
            continue;
        };
        if !line
            .split(" | ")
            .skip(1)
            .any(|field| field.split_once(": ").and_then(|(h, _)| count(h)).is_some())
        {
            continue;
        }
        let current = caption(&e.row.text)?;
        if key.as_ref().is_some_and(|k| k != &current) {
            return None;
        }
        key = Some(current);
    }
    let panel = rows(all, &key?)?;
    let mut names = std::collections::HashSet::new();
    let suffix = format!(" ({} rows)", panel.len());
    let mut pairs = Vec::new();
    for r in &panel {
        let e = r.parts.first()?;
        if r.axis != "Row"
            || !names.insert(r.name.to_lowercase())
            || e.row.section.as_deref() != Some(domain::dto::TABLE_ROW_SECTION)
            || !e.row.text.lines().next()?.ends_with(&suffix)
        {
            return None;
        }
        let [(a, x), (b, y)] = r.scores.as_slice() else {
            return None;
        };
        pairs.push(match count(a)?.cmp(&count(b)?) {
            std::cmp::Ordering::Equal => return None,
            std::cmp::Ordering::Greater => (*x, *y),
            std::cmp::Ordering::Less => (*y, *x),
        });
    }
    if pairs.len() < 2 {
        return None;
    }
    let value = super::maximum_difference(pairs.into_iter())?;
    let visible = panel.iter().flat_map(|r| r.parts).collect::<Vec<_>>();
    let step = Decision {
        action: "answer".into(),
        value,
        ids: visible.iter().map(|e| e.id).collect(),
    };
    Some(propose(&step, &visible).ok()?.answer)
}

fn numeric_fragment(text: &str) -> bool {
    text.split_whitespace()
        .filter(|w| decimal(w.trim_end_matches('%')).is_some())
        .nth(2)
        .is_some()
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
    let numeric = |s: &Excerpt<'_>| nearby(s) && numeric_fragment(s.text);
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
    let requested = question.to_lowercase();
    let each = [
        "both papers",
        "two papers",
        "each paper",
        "across papers",
        "both studies",
        "both documents",
        "two documents",
        "compare these papers",
        "compare the selected papers",
        "compare these documents",
        "compare the selected documents",
        "hai bài",
        "hai tài liệu",
        "so sánh các bài",
        "so sánh các tài liệu",
        "từng bài",
        "mỗi bài",
        "hai nghiên cứu",
    ]
    .iter()
    .any(|phrase| {
        requested.match_indices(phrase).any(|(start, _)| {
            !requested[..start].ends_with(char::is_alphanumeric)
                && !requested[start + phrase.len()..].starts_with(char::is_alphanumeric)
        })
    });
    if each
        && (partial
            || all.first()?.row.paper_id == all.last()?.row.paper_id
            || all
                .chunk_by(|a, b| a.row.paper_id == b.row.paper_id)
                .any(|paper| {
                    !proposal.answer.citations.iter().any(|c| {
                        paper
                            .first()
                            .is_some_and(|p| c.paper_id == Some(p.row.paper_id))
                    })
                }))
    {
        return None;
    }
    let mut keys = Vec::new();
    let mut ids = proposal.proof.clone();
    let mut added = Vec::new();
    let mut include = |anchor, id| {
        if !ids.contains(&id) {
            ids.push(id);
            added.push((anchor, id));
        }
        (ids.len() <= 10).then_some(())
    };
    let claim = proposal
        .claim
        .split('[')
        .next()?
        .trim()
        .trim_end_matches(['.', '!']);
    let binary = proposal.proof.len() == 1
        && matches!(claim.to_lowercase().as_str(), "yes" | "no" | "có" | "không");
    for &id in &proposal.proof {
        let e = proof(id)?;
        // A hard cut can separate the baseline from the result or split a grid.
        let grid = !binary && comparative && numeric_fragment(e.text);
        if e.row_id.is_none() && (binary || grid) {
            let related = |s: &&Excerpt<'_>| {
                s.row.passage_id == e.row.passage_id && (!grid || numeric_fragment(s.text))
            };
            let before = all[..id - 1].iter().rev().take_while(related);
            let after = all[id..].iter().take_while(related);
            let limit = if grid { 10 } else { 1 };
            for part in before.take(limit).chain(after.take(limit)) {
                include(id, part.id)?;
            }
        }
        // A list cut at an excerpt boundary loses the category and earlier exceptions.
        if e.row_id.is_none()
            && e.text.contains("”,")
            && let Some(prev) = id.checked_sub(1).and_then(proof)
            && prev.row.passage_id == e.row.passage_id
            && prev.text.contains("”,")
            && !prev.text.ends_with(['.', ';'])
        {
            include(id, prev.id)?;
        }
        if !comparative && !each {
            continue;
        }
        let paper = e.row.paper_id;
        if e.row_id.is_some() {
            if let Some(key) = caption(&e.row.text)
                && key.starts_with("table ")
                && !keys.iter().any(|(p, k, _)| *p == paper && k == &key)
            {
                if partial {
                    return None;
                }
                keys.push((paper, key, id));
            }
        } else if !partial {
            let words = e.text.split_whitespace();
            for (kind, n) in words.clone().zip(words.skip(1)) {
                if kind.eq_ignore_ascii_case("table")
                    && let Some(key) = domain::dto::visual_caption_key(kind, n)
                    && !keys.iter().any(|(p, k, _)| *p == paper && k == &key)
                {
                    if keys.len() >= 10 {
                        return None;
                    }
                    keys.push((paper, key, id));
                }
            }
        }
    }
    for (paper, key, anchor) in keys {
        let source = all
            .chunk_by(|a, b| a.row.paper_id == b.row.paper_id)
            .find(|group| group.first().is_some_and(|s| s.row.paper_id == paper))?;
        let peers = rows(source, &key)?;
        if peers.is_empty() {
            for id in linked_grid(source, &key)? {
                include(anchor, id)?;
            }
        }
        for row in peers {
            for part in row.parts {
                include(anchor, part.id)?;
            }
        }
    }
    if added.is_empty() {
        return Some(proposal);
    }
    // Reattach each peer to the claim that cited its anchor. Original IDs
    // were already validated, and propose validates the augmented set again.
    let mut claim = proposal.claim;
    if claim.contains("[S")
        || (claim.contains('[') && all.first()?.row.paper_id != all.last()?.row.paper_id)
    {
        let mut expanded = String::new();
        for part in claim.split_inclusive(']') {
            expanded.push_str(part);
            if let Some((_, markers)) = part.strip_suffix(']').and_then(|p| p.rsplit_once('[')) {
                for token in markers.split(',').map(str::trim) {
                    let id = token.trim_start_matches('S').parse::<usize>().ok()?;
                    for &(_, extra) in added.iter().filter(|(anchor, _)| *anchor == id) {
                        expanded.push_str(&format!(" [S{extra}]"));
                    }
                }
            }
        }
        claim = expanded;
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
            value: claim,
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
