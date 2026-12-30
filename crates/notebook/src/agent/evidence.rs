//! Local, read-only operations on the authorized turn snapshot.
use super::Decision;
use crate::{
    prompt::preview,
    validate::{ValidatedAnswer, has_claim},
};
use domain::{
    dto::{CitationView, visual_caption_key},
    enums::Outcome,
};
use search::hybrid::RetrievedPassage;
use serde_json::{Value, json};
use std::collections::HashSet;

pub(super) struct Excerpt<'a> {
    pub id: usize,
    pub(super) row: &'a RetrievedPassage,
    pub(super) text: &'a str,
    prefix_bytes: usize,
    // First excerpt ID of a labelled row, never a database identifier.
    pub(super) row_id: Option<usize>,
}

impl Excerpt<'_> {
    pub(super) fn location(&self) -> Value {
        let start = self.row.char_start + self.row.text[..self.prefix_bytes].chars().count() as i64;
        json!({"id":self.id,"paper":self.row.paper_id.get(),"passage":self.row.passage_id.get(),
            "page":self.row.page_start,"start":start,"end":start+self.text.chars().count() as i64,"row_id":self.row_id})
    }

    pub fn typed_data(&self) -> Value {
        let mut data = self.data();
        let key = if self.row.section.as_deref() == Some(domain::dto::EQUATION_SECTION) {
            data["kind"] = json!("equation");
            data["page"] = json!(self.row.page_start);
            None
        } else if self.row.section.as_deref() == Some(domain::dto::VECTOR_SERIES_SECTION) {
            data["kind"] = json!("chart_series");
            data["row_id"] = json!(self.row_id);
            caption(&self.row.text)
        } else if let Some(id) = self.row_id {
            data["row_id"] = json!(id);
            data["kind"] = json!("table_row");
            caption(&self.row.text)
        } else {
            let key = caption(self.text);
            data["kind"] = json!(match key.as_deref() {
                Some(k) if k.starts_with("table ") => "table_caption",
                Some(k) if k.starts_with("chart ") => "chart_caption",
                Some(_) => "figure_caption",
                None => "text",
            });
            key
        };
        if let Some(label) = key {
            data["label"] = json!(label);
            data["page"] = json!(preview(self.row, String::new()).page);
        }
        data
    }

    pub fn data(&self) -> Value {
        json!({"id":self.id,
            "title":preview(self.row,String::new()).paper_title,
            "section":self.row.section.as_deref().unwrap_or_default().chars().take(100).collect::<String>(),
            "quote":self.text})
    }

    fn citation(&self, position: usize) -> CitationView {
        let source = preview(self.row, format!("S{position}"));
        CitationView {
            marker: source.marker,
            paper_id: Some(source.paper_id),
            passage_id: Some(self.row.passage_id),
            paper_title: source.paper_title,
            page: source.page,
            quote: self.text.to_owned(),
        }
    }
}

pub(super) fn excerpts(rows: &[RetrievedPassage]) -> Vec<Excerpt<'_>> {
    let mut all = Vec::new();
    for row in rows {
        let trimmed = row.text.trim_end();
        let mut rest = trimmed.trim_start();
        while !rest.is_empty() {
            let end = rest.char_indices().nth(300).map_or(rest.len(), |(i, _)| i);
            let Some(prefix) = rest.get(..end) else { break };
            let cut = if end == rest.len() {
                end
            } else {
                prefix
                    .rfind(". ")
                    .map(|i| i + 1)
                    .filter(|i| *i >= end / 2)
                    .or_else(|| prefix.rfind(char::is_whitespace).filter(|i| *i > 0))
                    .unwrap_or(end)
            };
            let Some((text, tail)) = rest.split_at_checked(cut) else {
                break;
            };
            all.push(Excerpt {
                id: all.len() + 1,
                prefix_bytes: trimmed.len() - rest.len(),
                row,
                text,
                row_id: None,
            });
            rest = tail.trim_start();
        }
    }
    all
}

pub(super) fn group_rows(all: &mut [Excerpt<'_>]) {
    for parts in all.chunk_by_mut(|a, b| a.row.passage_id == b.row.passage_id) {
        if let Some(first) = parts.first()
            && (first.row.section.as_deref() == Some(domain::dto::VECTOR_SERIES_SECTION)
                || first
                    .row
                    .text
                    .trim()
                    .split_once('\n')
                    .is_some_and(|(header, fields)| {
                        fields.contains(" | ")
                            && !fields.contains('\n')
                            && caption(header).is_some_and(|key| key.starts_with("table "))
                    }))
        {
            let id = first.id;
            for part in parts {
                part.row_id = Some(id);
            }
        }
    }
}

// Searches can start inside a row. Admit the entire row in document order
// or skip it if the prompt or the ten-citation limit would split it.
pub(super) fn window<'a>(
    all: &'a [Excerpt<'a>],
    ranked: &[&'a Excerpt<'a>],
    limit: usize,
) -> Vec<&'a Excerpt<'a>> {
    let mut visible = Vec::new();
    let mut groups = HashSet::new();
    for &item in ranked {
        if visible.len() == limit {
            break;
        }
        if let Some(first) = item.row_id {
            if groups.insert(first) {
                let row = all
                    .iter()
                    .skip(first - 1)
                    .take_while(|s| s.row_id == Some(first));
                let remaining = (limit - visible.len()).min(10);
                if row.clone().take(remaining + 1).count() <= remaining {
                    visible.extend(row);
                }
            }
        } else {
            visible.push(item);
        }
    }
    visible
}

pub(super) fn caption_request(question: &str) -> Option<String> {
    let lower = question.trim().trim_end_matches(['?', '.']).to_lowercase();
    let target = [
        "what is the caption of ",
        "what is the caption for ",
        "quote the caption of ",
        "chú thích của ",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(prefix))?;
    let (kind, label) = target.trim_end_matches(" là gì").split_once(' ')?;
    visual_caption_key(
        match kind {
            "hình" => "figure",
            "bảng" => "table",
            _ => kind,
        },
        label,
    )
}

// Only quote a standalone printed line. Leave wrapped captions to the reader.
pub(super) fn lookup_caption(key: &str, all: &[Excerpt<'_>]) -> Option<ValidatedAnswer> {
    let mut found = None;
    for parts in all.chunk_by(|a, b| a.row.passage_id == b.row.passage_id) {
        let item = parts.first()?;
        for line in item
            .row
            .text
            .lines()
            .filter(|line| caption(line).as_deref() == Some(key))
        {
            if let Some((_, previous)) = found {
                if previous != line.trim() {
                    return Some(ValidatedAnswer::not_found());
                }
                continue;
            }
            found = Some((item, line.trim()));
        }
    }
    let Some((item, line)) = found else {
        return Some(ValidatedAnswer::not_found());
    };
    if line != item.row.text.trim()
        || line != item.text
        // PDF layout can leave the rest of a sentence in the next passage.
        || !line.ends_with(['.', '!', '?', '。'])
        || line.contains(['[', ']', '`'])
        || !line.split_whitespace().skip(2).any(has_claim)
    {
        return None;
    }
    Some(ValidatedAnswer {
        text: format!("`{line}` [S1]"),
        outcome: Outcome::Answered,
        flags: vec![],
        citations: vec![item.citation(1)],
    })
}

pub(super) fn initial<'a>(
    all: &'a [Excerpt<'a>],
    hits: &[RetrievedPassage],
) -> Vec<&'a Excerpt<'a>> {
    let mut rows = Vec::new();
    for hit in hits {
        rows.extend(all.iter().filter(|s| s.row.passage_id == hit.passage_id));
    }
    if rows.is_empty() {
        rows.extend(all.iter());
    }
    rows
}

// Keep the leading passages intact. Share remaining space across papers without
// changing excerpt IDs or splitting grouped rows.
pub(super) fn first_window<'a>(
    all: &'a [Excerpt<'a>],
    ranked: &[&'a Excerpt<'a>],
    limit: usize,
    question: &str,
) -> Vec<&'a Excerpt<'a>> {
    if ranked.len() > limit
        && ranked.iter().all(|s| {
            s.row_id.is_none() && s.row.section.as_deref() != Some(domain::dto::EQUATION_SECTION)
        })
        && ranked
            .iter()
            .any(|s| s.row.paper_id != ranked[0].row.paper_id)
    {
        let groups: Vec<_> = ranked
            .chunk_by(|a, b| a.row.passage_id == b.row.passage_id)
            .collect();
        let head = groups.iter().take(3).map(|g| g.len()).sum::<usize>();
        if head < limit {
            let tail = &groups[3..];
            let mut counts = vec![0; tail.len()];
            let mut left = limit - head;
            while left > 0 {
                for (parts, count) in tail.iter().zip(&mut counts) {
                    if left > 0 && *count < parts.len() {
                        *count += 1;
                        left -= 1;
                    }
                }
            }
            let mut visible = ranked[..head].to_vec();
            for (parts, count) in tail.iter().zip(counts) {
                visible.extend_from_slice(&parts[..count]);
            }
            return visible;
        }
    }
    let mut visible = window(all, ranked, limit);
    let Some(last) = visible.last().copied() else {
        return visible;
    };
    if visible.len() != limit || last.row_id.is_some() {
        return visible;
    }
    let same = |e: &&Excerpt<'_>| e.row.passage_id == last.row.passage_id;
    let count = visible.iter().rev().take_while(|e| same(e)).count();
    let start = limit - count;
    let Some(rest) = ranked.get(start..) else {
        return visible;
    };
    let parts = &rest[..rest.iter().take_while(|e| same(e)).count()];
    if parts.len() <= count
        || !parts
            .iter()
            .take(count)
            .map(|s| s.id)
            .eq(visible[start..].iter().map(|s| s.id))
    {
        return visible;
    }
    let lower = question.to_lowercase();
    let words: HashSet<_> = search::hybrid::query_terms(&lower)
        .filter(|w| w.len() >= 3)
        .collect();
    let scores: Vec<_> = parts.iter().map(|e| match_count(e.text, &words)).collect();
    let mut best = 0;
    let mut score = scores[..count].iter().sum::<usize>();
    let mut high = score;
    for (i, (old, new)) in scores.iter().zip(scores.iter().skip(count)).enumerate() {
        score = score - old + new;
        if score > high {
            high = score;
            best = i + 1;
        }
    }
    visible[start..].copy_from_slice(&parts[best..best + count]);
    visible
}

pub(super) fn caption(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let (kind, number) = (words.next()?, words.next()?);
        if !number.ends_with([':', '.']) {
            return None;
        }
        visual_caption_key(kind, number)
    })
}

// Include variable definitions next to a unique printed equation. Never cross papers.
pub(super) fn prefer_equation<'a>(
    question: &str,
    all: &'a [Excerpt<'a>],
    visible: &mut Vec<&'a Excerpt<'a>>,
) -> Option<()> {
    let lower = question.to_lowercase();
    let mut ids = ["equation (", "formula (", "phương trình (", "công thức ("]
        .into_iter()
        .flat_map(|p| lower.match_indices(p))
        .filter_map(|(i, p)| lower.get(i + p.len()..)?.split_once(')').map(|v| v.0));
    let id = ids.next()?;
    if ids.next().is_some() || id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let suffix = format!(" ({id})");
    let mut hits = all.iter().enumerate().filter(|(_, e)| {
        e.row.section.as_deref() == Some(domain::dto::EQUATION_SECTION) && e.text.ends_with(&suffix)
    });
    let (i, eq) = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    let mut context = vec![eq];
    for item in all.iter().skip(i.saturating_sub(1)).take(3) {
        if item.id != eq.id
            && item.row.paper_id == eq.row.paper_id
            && item.row.page_start == eq.row.page_start
            && item.row.page_end == eq.row.page_end
            && item.row_id.is_none()
            && caption(item.text).is_none()
        {
            context.push(item);
        }
    }
    visible.retain(|v| !context.iter().any(|c| v.id == c.id));
    visible.splice(..0, context);
    Some(())
}

// A caption can be above or below the data. Neighbors are candidates only.
pub(super) fn prefer_caption<'a>(
    question: &str,
    all: &'a [Excerpt<'a>],
    visible: &mut Vec<&'a Excerpt<'a>>,
) -> Option<usize> {
    if all
        .windows(2)
        .any(|p| p[0].row.paper_id != p[1].row.paper_id)
    {
        return None;
    }
    let words = question.split_whitespace();
    let mut labels = words
        .clone()
        .zip(words.skip(1))
        .filter_map(|(kind, label)| visual_caption_key(kind, label.trim_end_matches('?')));
    let explicit = labels.next();
    if labels.next().is_some() {
        return None;
    }
    let mut matches = all.iter().enumerate().filter(|(_, s)| {
        if s.row_id.is_some() {
            return false;
        }
        let Some(key) = caption(s.text) else {
            return false;
        };
        if let Some(label) = &explicit {
            return *label == key;
        }
        // A high ranking passage may continue a split figure caption.
        key.starts_with("figure ")
            && visible.iter().take(12).any(|hit| {
                (hit.id == s.id || hit.id == s.id + 1)
                    && hit.row.page_start <= s.row.page_end
                    && hit.text.split_whitespace().any(|w| {
                        w.len() >= 5
                            && question
                                .split_whitespace()
                                .any(|q| q.eq_ignore_ascii_case(w))
                    })
            })
    });
    let (index, anchor) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let same_region = |s: &&Excerpt<'_>| {
        s.row.page_start <= anchor.row.page_end
            && s.row.page_end >= anchor.row.page_start
            && caption(s.text).is_none()
    };
    let mut nearby = all[..index]
        .iter()
        .rev()
        .take(6)
        .take_while(same_region)
        .collect::<Vec<_>>();
    nearby.reverse();
    nearby.push(anchor);
    // Derived rows are appended after the page body, far from the printed caption.
    let label = caption(anchor.text)?;
    nearby.extend(
        all.iter()
            .filter(|s| {
                s.row_id == Some(s.id)
                    && s.row.paper_id == anchor.row.paper_id
                    && s.row.page_start == anchor.row.page_start
                    && caption(&s.row.text).as_ref() == Some(&label)
            })
            .take(16),
    );
    nearby.extend(all[index + 1..].iter().take(6).take_while(same_region));
    if question
        .split_whitespace()
        .any(|w| w.eq_ignore_ascii_case("baselines") || w.eq_ignore_ascii_case("baseline"))
    {
        let mut headings = all.iter().enumerate().filter(|(_, s)| {
            s.text.lines().any(|line| {
                line.trim()
                    .trim_end_matches(['.', ':'])
                    .eq_ignore_ascii_case("baselines")
            })
        });
        if let Some((start, _)) = headings.next()
            && headings.next().is_none()
        {
            for s in all.iter().skip(start).take(4) {
                if !nearby.iter().any(|r| r.id == s.id) {
                    nearby.push(s);
                }
            }
        }
    }
    visible.retain(|s| !nearby.iter().any(|r| r.id == s.id));
    visible.splice(..0, nearby);
    explicit.map(|_| index)
}

pub(super) fn dataset_question(question: &str) -> bool {
    let lower = question.to_lowercase();
    let q = lower.split('?').next().unwrap_or_default();
    q.contains("dataset")
        && ["which ", "what "].iter().any(|w| q.contains(w))
        && [
            "derived from",
            "based on",
            "did the authors use",
            "does this paper use",
            "did this study use",
        ]
        .iter()
        .any(|w| q.contains(w))
        && !["prior work", "previous work", "baseline", "other studies"]
            .iter()
            .any(|w| q.contains(w))
}

// Use the same sentence for the attribution and the name, even in mixed related-work paragraphs.
pub(super) fn attribution(text: &str, name: &str) -> bool {
    let lower = text.to_lowercase();
    let name = name.to_lowercase();
    lower.split(['.', '!', '?', '\n', ';']).any(|sentence| {
        let sentence = sentence.trim();
        if !sentence.contains("dataset")
            || [
                "prior work",
                "previous work",
                " not ",
                " instead of ",
                " rather than ",
            ]
            .iter()
            .any(|w| sentence.contains(w))
        {
            return false;
        }
        let direct = [
            "we used ",
            "we use ",
            "we built ",
            "we construct",
            "we prepared ",
            "our dataset ",
            "our benchmark ",
        ]
        .iter()
        .any(|prefix| sentence.starts_with(prefix));
        direct
            && (name.is_empty()
                || sentence.match_indices(&name).any(|(i, _)| {
                    let boundary = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '+');
                    !sentence[..i].ends_with(boundary)
                        && !sentence[i + name.len()..].starts_with(boundary)
                }))
    })
}

pub(super) fn baseline(question: &str) -> bool {
    let q = question.to_lowercase();
    q.contains("baseline") || q.contains("mô hình cơ sở")
}

// External systems may be introduced as comparisons without the word "baseline".
pub(super) fn prefer_comparators<'a>(all: &'a [Excerpt<'a>], ranked: &mut Vec<&'a Excerpt<'a>>) {
    let mut leads = vec![];
    for e in all {
        if e.row_id.is_some() {
            continue;
        }
        let text = e.text.to_lowercase();
        if [
            "for comparison",
            "we compare",
            "compared against",
            "để so sánh",
        ]
        .iter()
        .any(|phrase| text.contains(phrase))
        {
            if leads
                .last()
                .is_none_or(|last: &&Excerpt<'_>| last.id != e.id)
            {
                leads.push(e);
            }
            if let Some(next) = all.get(e.id)
                && next.row.passage_id == e.row.passage_id
                && next.row_id.is_none()
            {
                leads.push(next);
            }
            if leads.len() >= 4 {
                leads.truncate(4);
                break;
            }
        }
    }
    ranked.retain(|e| !leads.iter().any(|lead| lead.id == e.id));
    ranked.splice(..0, leads);
}

fn match_count(text: &str, terms: &HashSet<&str>) -> usize {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| terms.contains(word))
        .collect::<HashSet<_>>()
        .len()
}

// Only reopen a clean abstention for new evidence. Give the existing list
// search priority, then look beyond the clipped window for specific matches.
pub(super) fn recovery_leads<'a>(
    question: &str,
    all: &'a [Excerpt<'a>],
    hits: &[RetrievedPassage],
    seen: &HashSet<usize>,
) -> Vec<&'a Excerpt<'a>> {
    let previous: HashSet<_> = all
        .iter()
        .filter(|e| seen.contains(&e.id))
        .map(|e| e.text)
        .collect();
    let unseen = all.iter().filter(|e| !previous.contains(e.text));
    // A selected passage may never have reached the reader. Give each
    // passage a turn before taking a second excerpt from the same one.
    let mut pending: Vec<_> = hits
        .iter()
        .map(|hit| {
            all.iter()
                .filter(move |e| e.row.passage_id == hit.passage_id)
                .filter(|e| !previous.contains(e.text))
        })
        .collect();
    let mut clipped = Vec::new();
    while clipped.len() < 20 {
        let before = clipped.len();
        clipped.extend(
            pending
                .iter_mut()
                .filter_map(Iterator::next)
                .take(20 - before),
        );
        if clipped.len() == before {
            break;
        }
    }
    let mut leads = matching_leads(question, unseen);
    clipped.retain(|e| !leads.iter().any(|lead| lead.id == e.id));
    leads.extend(clipped);
    // Leave room for the reader's earlier context in the final 32 excerpts.
    window(all, &leads, 20)
}

pub(super) fn matching_leads<'a>(
    question: &str,
    unseen: impl Iterator<Item = &'a Excerpt<'a>> + Clone,
) -> Vec<&'a Excerpt<'a>> {
    let q = question.to_lowercase();
    let list = list_terms(&q);
    if !list.is_empty() {
        let leads: Vec<_> = unseen
            .clone()
            .filter(|e| {
                let text = e.text.to_lowercase();
                list.iter().any(|term| text.contains(term))
            })
            .take(8)
            .collect();
        if !leads.is_empty() {
            return leads;
        }
    }

    const GENERIC: &[&str] = &[
        "did", "does", "they", "their", "this", "that", "used", "use", "many", "much", "were",
        "paper", "study", "authors", "model", "nào", "không", "của", "được", "trong", "này",
    ];
    let terms: HashSet<_> = search::hybrid::query_terms(&q)
        .filter(|w| w.chars().count() >= 3 && !GENERIC.contains(w))
        .collect();
    if terms.len() < 2 {
        return Vec::new();
    }
    // For longer questions require at least half the distinct content words.
    // Keep only the eight best leads, in document order for ties.
    let minimum = terms.len().div_ceil(2).max(2);
    let mut best = Vec::new();
    for e in unseen {
        let score = match_count(e.text, &terms);
        if score < minimum {
            continue;
        }
        let index = best.partition_point(|(other, _)| *other >= score);
        if index < 8 {
            best.insert(index, (score, e));
            best.truncate(8);
        }
    }
    best.into_iter().map(|(_, e)| e).collect()
}

fn list_terms(q: &str) -> &'static [&'static str] {
    if !["what ", "which ", "list ", "identify ", "name "]
        .iter()
        .any(|prefix| q.starts_with(prefix))
        && ![" nào", "liệt kê", " là gì"]
            .iter()
            .any(|phrase| q.contains(phrase))
    {
        return &[];
    }
    const DATA: &[&str] = &["dataset", "data set", "corpus", "corpora", "bộ dữ liệu"];
    if baseline(q) {
        &["baseline", "for comparison", "mô hình cơ sở"]
    } else if DATA.iter().any(|term| q.contains(term)) {
        DATA
    } else {
        &[]
    }
}

pub(super) fn grep<'a>(
    all: &'a [Excerpt<'a>],
    seen: &HashSet<usize>,
    query: &str,
) -> Vec<&'a Excerpt<'a>> {
    let term = query.trim().to_lowercase();
    if term.is_empty() {
        return Vec::new();
    }
    all.iter()
        .filter(|s| {
            !seen.contains(&s.id)
                && (s.text.to_lowercase().contains(&term)
                    || s.row
                        .section
                        .as_ref()
                        .is_some_and(|label| label.to_lowercase().contains(&term)))
        })
        .collect()
}

#[derive(serde::Serialize)]
struct Claim {
    text: String,
    cited_ids: Vec<usize>,
}

pub(super) struct Proposal {
    claims: Vec<Claim>,
    pub answer: ValidatedAnswer,
    pub claim: String,
    pub proof: Vec<usize>,
}

// A near-copy can introduce a new property between two otherwise exact phrases.
// Leave reworded answers and multi-source synthesis to the semantic reviewer.
fn unsupported_insertion(claim: &str, quote: &str) -> bool {
    fn words(text: &str) -> Vec<&str> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty() && !matches!(*w, "a" | "an" | "the"))
            .collect()
    }
    let claim = claim.to_lowercase();
    let mut draft = words(&claim);
    if draft.len() < 5 {
        return false;
    }
    let quote = quote.to_lowercase();
    let source = words(&quote);
    let known: HashSet<_> = source.iter().copied().collect();
    let Some(start) = draft.iter().position(|w| !known.contains(w)) else {
        return false;
    };
    let added = draft[start..]
        .iter()
        .take_while(|w| !known.contains(**w))
        .count();
    if start < 2 || added > 3 || draft.len() - start - added < 2 {
        return false;
    }
    draft.drain(start..start + added);
    source.windows(draft.len()).any(|window| window == draft)
}

// A negation in an unrelated sentence cannot justify "No". The reviewer checks meaning.
pub(crate) fn negative_evidence(question: &str, quote: &str) -> bool {
    const SIGNALS: &[&str] = &[
        "no", "not", "never", "without", "neither", "none", "cannot", "instead", "only", "except",
        "excluded", "manually", "không", "chưa", "chỉ",
    ];
    let terms: Vec<_> = search::hybrid::query_terms(question)
        .filter(|word| {
            !SIGNALS.contains(word)
                && !["they", "their", "did", "do", "does", "có", "họ"].contains(word)
        })
        .collect();
    quote
        .to_lowercase()
        .split(['.', '!', '?', ';', '\n'])
        .any(|sentence| {
            let mut words = sentence.split(|c: char| !c.is_alphanumeric());
            words.clone().any(|word| SIGNALS.contains(&word))
                && words.any(|word| terms.contains(&word))
        })
}

impl Proposal {
    pub(super) fn claim_count(&self) -> usize {
        self.claims.len().max(1)
    }

    pub(super) fn covers(&self, parts: usize, assigned: &[usize]) -> bool {
        if assigned.len() != parts {
            return false;
        }
        let mut seen = HashSet::new();
        assigned.iter().all(|n| {
            n.checked_sub(1)
                .and_then(|i| self.claims.get(i))
                .is_some_and(|c| seen.insert(c.text.to_lowercase()))
        })
    }

    pub(super) fn single_claim(&self) -> Option<&str> {
        match self.claims.as_slice() {
            [] => Some(&self.claim),
            [claim] => Some(&claim.text),
            _ => None,
        }
    }

    // shortcut: detect literal two-word details in parentheses. Paraphrases
    // still need semantic review.
    pub(super) fn misplaced_detail<'a>(&self, all: &'a [Excerpt<'a>]) -> Option<&'a Excerpt<'a>> {
        let mut checked = 0;
        for claim in &self.claims {
            for tail in claim.text.split('(').skip(1) {
                let Some((detail, _)) = tail.split_once(')') else {
                    continue;
                };
                let words = detail
                    .split_whitespace()
                    .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()));
                for (a, b) in words.clone().zip(words.skip(1)) {
                    if a.len() < 4 || b.len() < 4 {
                        continue;
                    }
                    if checked == 8 {
                        return None;
                    }
                    checked += 1;
                    let phrase = format!("{a} {b}").to_lowercase();
                    let matches = |e: &Excerpt<'_>| {
                        crate::validate::scope::contains_phrase(&e.text.to_lowercase(), &phrase)
                    };
                    let mut cited = claim
                        .cited_ids
                        .iter()
                        .filter_map(|id| id.checked_sub(1).and_then(|i| all.get(i)));
                    if !cited.any(matches)
                        && let Some(lead) = all.iter().find(|e| matches(e))
                    {
                        return Some(lead);
                    }
                }
            }
        }
        None
    }

    // A name elsewhere in the paper is a lead for the reader, never an automatic citation.
    pub(super) fn missing_names<'a>(
        &self,
        question: &str,
        all: &'a [Excerpt<'a>],
    ) -> Vec<&'a Excerpt<'a>> {
        let mut missing = HashSet::new();
        let mut check = |text: &str, ids: &[usize]| {
            for word in text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| {
                    w.starts_with(char::is_uppercase)
                        && !matches!(
                            *w,
                            "This"
                                | "These"
                                | "That"
                                | "They"
                                | "Their"
                                | "Both"
                                | "Each"
                                | "Không"
                                | "Trong"
                        )
                        && (w.chars().count() >= 4
                            || w.chars().filter(|c| c.is_uppercase()).count() >= 2)
                })
                .take(16)
            {
                let mentioned = |s: &str| {
                    s.split(|c: char| !c.is_alphanumeric())
                        .any(|w| w.eq_ignore_ascii_case(word))
                };
                if missing.len() >= 16 {
                    break;
                }
                if !mentioned(question)
                    && !ids.iter().any(|&id| {
                        id.checked_sub(1)
                            .and_then(|i| all.get(i))
                            .is_some_and(|e| mentioned(e.text))
                    })
                {
                    missing.insert(word.to_owned());
                }
            }
        };
        if self.claims.is_empty() {
            check(&self.claim, &self.proof);
        } else {
            for claim in &self.claims {
                check(&claim.text, &claim.cited_ids);
            }
        }
        if missing.is_empty() {
            return vec![];
        }
        let mut leads = vec![];
        for e in all {
            let mut found = false;
            for word in e.text.split(|c: char| !c.is_alphanumeric()) {
                found |= missing.remove(word);
            }
            if found {
                leads.push(e);
            }
            if missing.is_empty() || leads.len() == 8 {
                break;
            }
        }
        leads
    }

    /// Check each claim after adding any split rows and adjacent excerpts.
    pub(super) fn prepare_review(
        &self,
        question: &str,
        all: &[Excerpt<'_>],
        candidate: &mut Value,
    ) -> bool {
        let lower = question.to_lowercase();
        let prior = |s: &str| {
            [
                "related work",
                "prior work",
                "previous work",
                "previous studies",
                "công trình liên quan",
                "nghiên cứu trước",
            ]
            .iter()
            .any(|phrase| s.contains(phrase))
        };
        let study = !prior(&lower)
            && !lower.contains("background")
            && ([
                "they ",
                "their ",
                "authors",
                "this paper",
                "this study",
                "họ ",
                "tác giả",
                "bài này",
                "nghiên cứu này",
            ]
            .iter()
            .any(|phrase| lower.contains(phrase))
                || lower.split(|c: char| !c.is_alphanumeric()).any(|w| {
                    matches!(
                        w,
                        "used"
                            | "obtained"
                            | "evaluated"
                            | "trained"
                            | "reported"
                            | "extracted"
                            | "collected"
                            | "annotated"
                    )
                }));
        let supported = |claim: &str, ids: &[usize]| {
            if crate::validate::chat_claims(claim)
                .filter(|part| has_claim(part))
                .count()
                != 1
            {
                return false;
            }
            let negative = matches!(
                claim
                    .trim()
                    .trim_end_matches(['.', '!'])
                    .to_lowercase()
                    .as_str(),
                "no" | "không"
            );
            ids.iter().any(|&id| {
                let Some(e) = id.checked_sub(1).and_then(|i| all.get(i)) else {
                    return false;
                };
                if ids.len() == 1 && unsupported_insertion(claim, e.text) {
                    return false;
                }
                if study && let Some(section) = &e.row.section {
                    let section = section.to_lowercase();
                    if prior(&section) || section.contains("background") {
                        return false;
                    }
                }
                if negative {
                    negative_evidence(&lower, e.text)
                } else {
                    crate::validate::scope::affirmative_condition(&lower, claim, e.text)
                }
            })
        };
        if self.claims.is_empty() {
            return self.claim.lines().count() == 1 && supported(&self.claim, &self.proof);
        }
        if self.claims.len() > 1 {
            candidate["claims"] = json!(self.claims);
        }
        self.claims.iter().all(|c| supported(&c.text, &c.cited_ids))
    }
}

pub(super) fn propose(
    action: &Decision,
    visible: &[&Excerpt<'_>],
) -> Result<Proposal, &'static str> {
    let mut proof = action.ids.clone();
    let text = match action.action.as_str() {
        "abstain" => {
            return Ok(Proposal {
                answer: ValidatedAnswer::not_found(),
                claim: String::new(),
                proof: vec![],
                claims: vec![],
            });
        }
        "calculate" => {
            proof.clear();
            calculate(&action.value, visible, &action.ids, &mut proof)
                .ok_or(
                    "Use an integer expression such as 12 + 14. Each number must appear in one cited excerpt.",
                )?
                .to_string()
        }
        "answer" if has_claim(&action.value) => action.value.trim().to_owned(),
        _ => {
            return Err("Supply a nonempty answer or choose another action.");
        }
    };
    // A value at the end of a row needs the earlier headers and dimensions.
    // Inline answers still have to name every part in their own markers.
    for item in visible {
        if let Some(group) = item.row_id
            && !proof.contains(&item.id)
            && visible
                .iter()
                .any(|s| s.row_id == Some(group) && proof.contains(&s.id))
        {
            proof.push(item.id);
        }
    }
    if proof.is_empty() || proof.len() > 10 {
        return Err("Provide 1 to 10 evidence IDs for this answer.");
    }
    let mut answer = ValidatedAnswer {
        text: text.clone(),
        outcome: Outcome::Answered,
        flags: vec![],
        citations: vec![],
    };
    for id in &proof {
        let row = visible
            .iter()
            .find(|s| s.id == *id)
            .ok_or("Use only evidence IDs shown in this request.")?;
        let citation = row.citation(answer.citations.len() + 1);
        answer.citations.push(citation);
    }
    let multiple_papers = answer
        .citations
        .windows(2)
        .any(|pair| pair[0].paper_id != pair[1].paper_id);
    let mut claims = Vec::new();
    if text.contains("[S") || (multiple_papers && (text.contains('[') || text.contains('\n'))) {
        answer.text = inline_citations(&text, &proof, &mut claims)?;
    } else {
        for citation in &answer.citations {
            answer.text.push_str(&format!(" [{}]", citation.marker));
        }
    }
    Ok(Proposal {
        answer,
        claim: text,
        claims,
        proof,
    })
}

// The reviewer sees excerpt IDs. The saved answer uses compact, answer-local IDs.
fn inline_citations(
    text: &str,
    proof: &[usize],
    claims: &mut Vec<Claim>,
) -> Result<String, &'static str> {
    const INVALID: &str = "Cite each line with [S17] style excerpt IDs matching ids.";
    let mut used = HashSet::new();
    let mut rendered = String::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        if !rendered.is_empty() {
            rendered.push_str("\n\n");
        }
        let (claim, markers) = line.split_once('[').ok_or(INVALID)?;
        if !has_claim(claim) {
            return Err(INVALID);
        }
        rendered.push_str(claim);
        claims.push(Claim {
            text: claim.trim().into(),
            cited_ids: vec![],
        });
        for marker in markers.split('[') {
            let (group, rest) = marker.split_once(']').ok_or(INVALID)?;
            rendered.push('[');
            for (i, token) in group.split(',').enumerate() {
                let token = token.trim();
                let num = token.strip_prefix('S').unwrap_or(token);
                let id = num.parse::<usize>().map_err(|_| INVALID)?;
                let index = proof.iter().position(|p| *p == id).ok_or(INVALID)?;
                used.insert(id);
                claims.last_mut().ok_or(INVALID)?.cited_ids.push(id);
                if i > 0 {
                    rendered.push_str(", ");
                }
                rendered.push_str(&format!("S{}", index + 1));
            }
            rendered.push(']');
            rendered.push_str(rest);
            let next = rest.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, '.' | ',' | ';' | '!')
            });
            if !next.is_empty() {
                claims.push(Claim {
                    text: next.trim().into(),
                    cited_ids: vec![],
                });
            }
        }
    }
    if used.len() != proof.len() {
        return Err(INVALID);
    }
    Ok(rendered)
}

// Evaluate an integer expression with normal precedence. No host calls, free
// constants, loops or truncating division. Resolve provenance before use.
fn calculate(
    program: &str,
    visible: &[&Excerpt<'_>],
    ids: &[usize],
    proof: &mut Vec<usize>,
) -> Option<i64> {
    let mut rest = program.trim();
    let mut terms = Vec::<i64>::new();
    let mut op = '+';
    let mut count = 0;
    loop {
        let digits = rest.strip_prefix('-').unwrap_or(rest);
        let end = digits.bytes().take_while(u8::is_ascii_digit).count();
        let tail = digits.get(end..)?;
        let literal = rest.get(..rest.len().checked_sub(tail.len())?)?;
        let value = literal.parse::<i64>().ok()?;
        let mut matches = visible.iter().filter(|s| {
            (ids.is_empty() || ids.contains(&s.id))
                && s.text.split_whitespace().any(|word| {
                    word.trim_matches(['(', ')', '[', ']', ',', ':', ';', '%'])
                        .trim_end_matches('.')
                        == literal
                })
        });
        let id = matches.next()?.id;
        if matches.next().is_some() {
            return None;
        }
        if !proof.contains(&id) {
            proof.push(id);
        }
        count += 1;
        let term = match op {
            '+' => value,
            '-' => value.checked_neg()?,
            '*' => terms.pop()?.checked_mul(value)?,
            '/' => {
                let numerator = terms.pop()?;
                if numerator.checked_rem(value)? != 0 {
                    return None;
                }
                numerator.checked_div(value)?
            }
            _ => return None,
        };
        terms.push(term);
        let mut chars = tail.trim_start().chars();
        let Some(next) = chars.next() else { break };
        op = next;
        rest = chars.as_str().trim_start();
    }
    if count < 2 {
        return None;
    }
    terms.into_iter().try_fold(0i64, i64::checked_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_copy_must_not_insert_new_properties() {
        let source = "Participants completed online questionnaires.";
        let draft = "Participants completed anonymous online questionnaires.";
        assert!(unsupported_insertion(draft, source));
        assert!(unsupported_insertion(
            "Họ điền phiếu ẩn danh trực tuyến.",
            "Họ điền phiếu trực tuyến."
        ));
        assert!(!unsupported_insertion(draft, draft));
        assert!(!unsupported_insertion(
            "Participants completed the online questionnaires.",
            source
        ));
        assert!(!unsupported_insertion(
            "Participants filled in a survey online.",
            source
        ));
    }
    use domain::ids::{PaperId, PassageId};

    #[test]
    fn review_compares_only_complete_source_local_tables() -> Result<(), &'static str> {
        let source = include_str!("../../../../fixtures/grounding/agentic/sources/metrics.md")
            .replace("\r\n", "\n");
        let other = source
            .replace("Validation", "Testing")
            .replace("Cedar", "Maple");
        let rows = [&source, &other]
            .into_iter()
            .flat_map(|s| s.trim().split("\n\n"))
            .enumerate()
            .map(|(i, text)| RetrievedPassage {
                passage_id: PassageId::new(i as i64 + 1),
                paper_id: PaperId::new(i as i64 / 2 + 1),
                paper_title: format!("Paper {}", i / 2 + 1),
                year: None,
                page_start: 1,
                page_end: 1,
                section: None,
                text: text.into(),
                char_start: 0,
                char_end: text.len() as i64,
                score: 1.,
                fts_rank: None,
                vector_rank: None,
                cosine: None,
            })
            .collect::<Vec<_>>();
        let mut all = excerpts(&rows);
        group_rows(&mut all);
        let visible = initial(&all, &[]);
        let check = |question: &str, value: &str, ids: Vec<usize>| {
            let p = propose(
                &Decision {
                    action: "answer".into(),
                    value: value.into(),
                    ids,
                },
                &visible,
            )
            .ok()?;
            super::super::table::complete(question, p, &all, false, &mut json!({"evidence":[]}))
        };
        for question in [
            "Compare both papers",
            "Compare these papers",
            "Compare the selected papers",
            "So sánh hai tài liệu",
        ] {
            assert!(
                check(question, "Cedar wins", vec![1]).is_none(),
                "{question}"
            );
        }
        let result = check(
            "Compare both papers",
            "Cedar [S1].\nMaple [S3].",
            vec![1, 3],
        )
        .ok_or("missing paired answer")?;
        assert!(check("Triển khai bài toán nào?", "Cedar", vec![1]).is_some());
        assert_eq!(result.proof, vec![1, 3, 2, 4]);
        assert_eq!(result.answer.text, "Cedar [S1] [S3].\n\nMaple [S2] [S4].");
        Ok(())
    }

    #[test]
    fn grouped_excerpt_ids_are_not_displayed_as_article_numbers() {
        for claim in [
            "First [170, 232]. Second [10].",
            "First [S170, S232]. Second [S10].",
        ] {
            assert_eq!(
                inline_citations(claim, &[170, 232, 10], &mut vec![]).as_deref(),
                Ok("First [S1, S2]. Second [S3].")
            );
        }
        assert!(inline_citations("First [170, 999].", &[170, 232], &mut vec![]).is_err());
    }

    #[test]
    fn inline_markers_bind_only_to_their_visible_excerpt() -> Result<(), &'static str> {
        let source = include_str!("../../../../fixtures/grounding/agentic/sources/groups.md");
        let rows = source
            .lines()
            .filter(|line| !line.is_empty())
            .enumerate()
            .map(|(i, text)| RetrievedPassage {
                passage_id: PassageId::new(i as i64 + 5),
                paper_id: PaperId::new(i as i64 + 8),
                paper_title: format!("Study {i}"),
                year: None,
                page_start: 1,
                page_end: 1,
                section: None,
                text: text.into(),
                char_start: 0,
                char_end: text.len() as i64,
                score: 1.,
                fts_rank: None,
                vector_rank: None,
                cosine: None,
            })
            .collect::<Vec<_>>();
        let all = excerpts(&rows);
        let visible = initial(&all, &[]);
        let mut step = Decision {
            action: "answer".into(),
            value: "Cedar 106 [S1].\nMaple 163 [S2].".into(),
            ids: vec![2, 1],
        };
        let answer = propose(&step, &visible)?.answer;
        assert_eq!(answer.text, "Cedar 106 [S2].\n\nMaple 163 [S1].");
        let [maple, cedar] = answer.citations.as_slice() else {
            return Err("missing citations");
        };
        assert_eq!(maple.marker, "S1");
        assert!(maple.quote.contains("163"));
        assert_eq!(cedar.passage_id, Some(PassageId::new(5)));
        assert!(cedar.quote.contains("106"));
        for bad in [
            "Cedar [S3]",
            "Cedar [S1]",
            "Cedar\nMaple [S2] [S1]",
            "Cedar [S1] [Sx]",
            "... [S1]\nMaple [S2]",
        ] {
            step.value = bad.into();
            assert!(propose(&step, &visible).is_err(), "{bad}");
        }
        let mut same_paper = rows;
        for row in &mut same_paper {
            row.paper_id = PaperId::new(8);
        }
        same_paper[1].section = Some("2 Related Work".into());
        let all = excerpts(&same_paper);
        let visible = initial(&all, &[]);
        let mut candidate = json!({});
        step.value = "Cedar 106 [S1].\nMaple 163 [S2].".into();
        let result = propose(&step, &visible)?;
        assert!(!result.prepare_review("What did they report?", &all, &mut candidate));
        assert!(result.prepare_review("What did prior work report?", &all, &mut candidate));
        assert_eq!(
            candidate["claims"],
            json!([{"text":"Cedar 106","cited_ids":[1]},{"text":"Maple 163","cited_ids":[2]}])
        );
        for invalid in [
            "Cedar [S1] [S2]. Uncited fact.",
            "Cedar\nMaple",
            "Cedar won. Maple failed [S1] [S2].",
        ] {
            step.value = invalid.into();
            assert!(!propose(&step, &visible)?.prepare_review(
                "What was found?",
                &all,
                &mut candidate
            ));
        }
        for bad in ["[", "[ [S1] [S2]", "... [S1, S2]", "[S2] [S1]"] {
            step.value = bad.into();
            assert!(propose(&step, &visible).is_err(), "{bad}");
        }
        for good in ["0", "Có", "−uᵀv/τ", "[1, 2]"] {
            step.value = good.into();
            assert_eq!(propose(&step, &visible)?.claim, good);
        }
        Ok(())
    }

    #[test]
    fn first_read_preserves_leaders_and_reaches_the_last_paper() {
        let mut rows: Vec<_> = (1..=5)
            .map(|id| RetrievedPassage {
                passage_id: PassageId::new(id),
                paper_id: PaperId::new(1),
                paper_title: "Evidence".into(),
                year: None,
                page_start: 1,
                page_end: 1,
                section: None,
                text: "x".repeat(900),
                char_start: 0,
                char_end: 900,
                score: 1.,
                fts_rank: None,
                vector_rank: None,
                cosine: None,
            })
            .collect();
        let ids = |rows: &[RetrievedPassage], limit| {
            let all = excerpts(rows);
            first_window(&all, &initial(&all, rows), limit, "unrelated")
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&rows, 10), (1..=10).collect::<Vec<_>>());
        rows[4].paper_id = PaperId::new(2);
        assert_eq!(ids(&rows, 12), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13]);
    }

    #[test]
    fn numbered_caption_brings_adjacent_rows_without_relabeling_evidence() {
        let rows = [
            "Overview",
            "Figure 4: Network",
            "Table 2: Results",
            "Maple 163",
            "Oak 47",
            "Table 20: Other",
        ]
        .into_iter()
        .enumerate()
        .map(|(i, text)| RetrievedPassage {
            passage_id: PassageId::new(i as i64 + 1),
            paper_id: PaperId::new(1),
            paper_title: "Groups".into(),
            year: None,
            page_start: 1,
            page_end: 1,
            section: None,
            text: text.into(),
            char_start: 0,
            char_end: text.len() as i64,
            score: 1.,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        })
        .collect::<Vec<_>>();
        let all = excerpts(&rows);
        let mut visible = initial(&all, &rows[..1]);
        prefer_caption("What is the Network diagram?", &all, &mut visible);
        assert_eq!(visible.len(), 1);
        let mut figure = initial(&all, &rows[1..2]);
        prefer_caption("What is the Network diagram?", &all, &mut figure);
        assert!(figure.iter().any(|s| s.id == 1));
        assert!(!figure.iter().any(|s| s.id == 3));
        prefer_caption("Compare Table 2 and Table 20", &all, &mut visible);
        assert_eq!(visible.len(), 1);
        prefer_caption("Maple in Table 2?", &all, &mut visible);
        assert!(visible.iter().any(|s| s.id == 4 && s.text == "Maple 163"));
        assert!(visible.iter().any(|s| s.id == 5));
        assert!(!visible.iter().any(|s| s.id == 6));
        assert_eq!(visible.iter().filter(|s| s.id == 1).count(), 1);
        let mut table = rows[2].clone();
        table.text = format!("Table 2: Counts\nGroup: {} | Oak: 47", "A ".repeat(155));
        let mut entries = excerpts(std::slice::from_ref(&table));
        group_rows(&mut entries);
        let tail = [&entries[1]];
        assert!(window(&entries, &tail, 1).is_empty());
        assert_eq!(window(&entries, &tail, 2)[0].id, 1);
        let mut equations = rows.clone();
        equations[3].section = Some(domain::dto::EQUATION_SECTION.into());
        equations[3].text = "y = 2x (7)".into();
        let eq = excerpts(&equations);
        let mut v = initial(&eq, &equations[..1]);
        prefer_equation("Giải thích công thức (7)", &eq, &mut v).unwrap();
        assert_eq!(v[0].text, "y = 2x (7)");
        assert_eq!(v[1].text, "Oak 47");
        assert!(prefer_equation("Equation (7) and equation (8)", &eq, &mut v).is_none());
        let mut paired = rows[2].clone();
        paired.section = Some(domain::dto::TABLE_ROW_SECTION.into());
        paired.text="Table 1: Cedar error on 3 regions. The XL model is gray-filled while S is unfilled. Base represents no tuning.\nRegions: Filled Base | East: 4 | West: 2 | North: 3".into();
        let query = "on which region does cedar xl with no tuning reach its second highest error?";
        let rank = |row: &RetrievedPassage| {
            super::super::comparison::rank_row(
                super::super::comparison::rank_request(query).unwrap(),
                &excerpts(std::slice::from_ref(row)),
            )
            .unwrap()
        };
        assert!(rank(&paired).text.starts_with("North "));
        paired.text = paired.text.replace("North: 3", "North: 2");
        assert_eq!(rank(&paired).outcome, Outcome::NotFound);
        let mut distant = rows.clone();
        table.passage_id = PassageId::new(17);
        distant.push(table);
        let mut all = excerpts(&distant);
        group_rows(&mut all);
        let mut selection = initial(&all, &distant[..1]);
        prefer_caption("Show Table 2", &all, &mut selection);
        assert!(selection.iter().any(|s| s.row_id.is_some()));
        assert_eq!(
            caption_request("Chú thích của Hình 2 là gì?").as_deref(),
            Some("figure 2")
        );
        assert!(caption_request("What is the caption of Figure 2 and Figure 3?").is_none());
        let mut separated = rows.clone();
        separated[3].page_start = 2;
        separated[3].page_end = 2;
        let all = excerpts(&separated);
        let mut selected = initial(&all, &separated[..1]);
        prefer_caption("Maple in Table 2?", &all, &mut selected);
        assert!(!selected.iter().any(|s| s.id >= 4));
        separated[3].paper_id = PaperId::new(2);
        let all = excerpts(&separated);
        let mut selected = initial(&all, &separated[..1]);
        prefer_caption("Maple in Table 2?", &all, &mut selected);
        assert_eq!(selected.len(), 1);
    }

    #[test]
    fn programs_bind_whole_operands_and_fail_closed() {
        let rows = [RetrievedPassage {
            passage_id: PassageId::new(5),
            paper_id: PaperId::new(3),
            paper_title: "Test".into(),
            year: None,
            page_start: 1,
            page_end: 1,
            section: None,
            text: "J48 1,234 3.2 0 2 7 8 9223372036854775807.".into(),
            char_start: 0,
            char_end: 40,
            score: 1.,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }];
        let all = excerpts(&rows);
        let visible = initial(&all, &[]);
        let run = |program| calculate(program, &visible, &[], &mut Vec::new());
        assert_eq!(run("8 / 2 * 7 - 2"), Some(26));
        assert_eq!(run("2+8*7"), Some(58));
        for bad in [
            "234+2",
            "3+2",
            "48+2",
            "8/0",
            "7/2",
            "7",
            "8 2",
            "8 +",
            "9223372036854775807+2",
            "8 eval",
        ] {
            assert_eq!(run(bad), None, "{bad}");
        }
    }
}
