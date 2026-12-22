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
}

impl Excerpt<'_> {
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
        let mut rest = row.text.trim();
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
                row,
                text,
            });
            rest = tail.trim_start();
        }
    }
    all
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

pub(super) struct Proposal {
    pub answer: ValidatedAnswer,
    pub claim: String,
    pub proof: Vec<usize>,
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
    if text.contains("[S") || (multiple_papers && (text.contains('[') || text.contains('\n'))) {
        answer.text = inline_citations(&text, &proof)?;
    } else {
        for citation in &answer.citations {
            answer.text.push_str(&format!(" [{}]", citation.marker));
        }
    }
    Ok(Proposal {
        answer,
        claim: text,
        proof,
    })
}

// The reviewer sees excerpt IDs. The saved answer uses compact, answer-local IDs.
fn inline_citations(text: &str, proof: &[usize]) -> Result<String, &'static str> {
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
        for marker in markers.split('[') {
            let (group, rest) = marker.split_once(']').ok_or(INVALID)?;
            rendered.push('[');
            for (i, token) in group.split(',').enumerate() {
                let token = token.trim();
                let num = token.strip_prefix('S').unwrap_or(token);
                let id = num.parse::<usize>().map_err(|_| INVALID)?;
                let index = proof.iter().position(|p| *p == id).ok_or(INVALID)?;
                used.insert(id);
                if i > 0 {
                    rendered.push_str(", ");
                }
                rendered.push_str(&format!("S{}", index + 1));
            }
            rendered.push(']');
            rendered.push_str(rest);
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
    use domain::ids::{PaperId, PassageId};

    #[test]
    fn grouped_excerpt_ids_are_not_displayed_as_article_numbers() {
        for claim in [
            "First [170, 232]. Second [10].",
            "First [S170, S232]. Second [S10].",
        ] {
            assert_eq!(
                inline_citations(claim, &[170, 232, 10]).as_deref(),
                Ok("First [S1, S2]. Second [S3].")
            );
        }
        assert!(inline_citations("First [170, 999].", &[170, 232]).is_err());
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
        let all = excerpts(&same_paper);
        let visible = initial(&all, &[]);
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
