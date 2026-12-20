//! Local, read-only operations on the authorized turn snapshot.
use super::Decision;
use crate::{prompt::preview, validate::ValidatedAnswer};
use domain::{dto::CitationView, enums::Outcome};
use search::hybrid::RetrievedPassage;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone)]
pub(super) struct Excerpt {
    pub id: usize,
    pub(super) row: std::sync::Arc<RetrievedPassage>,
    text: String,
    start: i64,
    pub(super) observation: Option<String>,
}

impl Excerpt {
    pub(super) fn snapshot(&self) -> Value {
        let mut item = self.data();
        item["passage"] = json!(self.row.passage_id.get());
        item["start"] = json!(self.start);
        item["end"] = json!(self.start.saturating_add(self.text.chars().count() as i64));
        item
    }

    pub fn data(&self) -> Value {
        json!({"id":self.id,"paper":self.row.paper_id.get(),
            "title":preview(&self.row,String::new()).paper_title,
            "section":self.row.section.as_deref().unwrap_or_default().chars().take(100).collect::<String>(),
            "page":self.row.page_start,"quote":self.text, "verified_image_text":self.observation})
    }

    fn citation(&self, position: usize) -> CitationView {
        let source = preview(&self.row, format!("S{position}"));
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

pub(super) fn excerpts(rows: &[RetrievedPassage]) -> Vec<Excerpt> {
    let mut all = Vec::new();
    for row in rows {
        let row = std::sync::Arc::new(row.clone());
        let mut rest = row.text.trim();
        let mut start = row
            .char_start
            .saturating_add(row.text.chars().take_while(|c| c.is_whitespace()).count() as i64);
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
                row: row.clone(),
                start,
                text: text.into(),
                observation: None,
            });
            rest = tail.trim_start();
            start = start
                .saturating_add(text.chars().count() as i64)
                .saturating_add(tail.chars().take_while(|c| c.is_whitespace()).count() as i64);
        }
    }
    all
}

/// Clip the authorized passage text itself, consuming overlap once. A missing
/// interval invalidates the comparison instead of silently shortening it.
pub(super) fn paragraphs(
    rows: &[RetrievedPassage],
    ranges: Vec<std::ops::Range<i64>>,
) -> Option<Vec<Excerpt>> {
    let mut clipped = Vec::new();
    let mut previous = 0;
    for range in ranges {
        if range.start < previous || range.is_empty() {
            return None;
        }
        let mut cursor = range.start;
        for row in rows {
            if row.char_end <= cursor || row.char_start > cursor {
                continue;
            }
            let end = range.end.min(row.char_end);
            let from = usize::try_from(cursor.checked_sub(row.char_start)?).ok()?;
            let count = usize::try_from(end.checked_sub(cursor)?).ok()?;
            let text: String = row.text.chars().skip(from).take(count).collect();
            if text.chars().count() != count {
                return None;
            }
            clipped.push(RetrievedPassage {
                text,
                char_start: cursor,
                char_end: end,
                ..row.clone()
            });
            cursor = end;
            if cursor == range.end {
                break;
            }
        }
        if cursor != range.end {
            return None;
        }
        previous = range.end;
    }
    let result = excerpts(&clipped);
    (!result.is_empty()).then_some(result)
}

pub(super) fn initial(all: &[Excerpt], hits: &[RetrievedPassage]) -> Vec<Excerpt> {
    let mut rows = Vec::new();
    for hit in hits {
        rows.extend(
            all.iter()
                .filter(|s| s.row.passage_id == hit.passage_id)
                .cloned(),
        );
    }
    if rows.is_empty() {
        rows.extend(all.iter().cloned());
    }
    rows
}

/// New IDs are sorted first. Subsequent prompt fitting can shorten only
/// the tail of the result page. Count that final prefix, excluding carryover.
pub(super) struct LookupPage {
    pub operation: String,
    pub matches: usize,
    pub available_unseen: usize,
    pub page_size: usize,
}

impl LookupPage {
    pub fn counts(&self, window: usize) -> (usize, usize) {
        let shown = self.page_size.min(window);
        (shown, self.available_unseen.min(shown))
    }

    pub fn feedback(&self, window: usize) -> String {
        let (shown, new) = self.counts(window);
        format!(
            "{} matches. Showing {shown}, including {new} new excerpts. {} unseen matches remain.",
            self.matches,
            self.available_unseen - new
        )
    }
}

pub(super) fn grep(all: &[Excerpt], seen: &HashSet<usize>, query: &str) -> Vec<Excerpt> {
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
        .cloned()
        .collect()
}

pub(super) struct Proposal {
    pub answer: ValidatedAnswer,
    pub claim: String,
    pub proof: Vec<usize>,
}

pub(super) fn propose(action: &Decision, visible: &[Excerpt]) -> Result<Proposal, &'static str> {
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
                    "Use at least two integers with +, -, * or exact division /. No parentheses or units. Each operand must appear as a whole number in exactly one of the selected excerpts. For a directly reported quantity use answer. Do not repeat a failed expression.",
                )?
                .to_string()
        }
        "answer" | "partial"
            if action.value.chars().any(char::is_alphanumeric) && !action.value.contains("[S") =>
        {
            action.value.trim().to_owned()
        }
        _ => {
            return Err(
                "Supply a plain answer without citation markers, or choose another action.",
            );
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
        answer.text.push_str(&format!(" [{}]", citation.marker));
        answer.citations.push(citation);
    }
    Ok(Proposal {
        answer,
        claim: text,
        proof,
    })
}

// Evaluate an integer expression with normal precedence. No host calls, free
// constants, loops or truncating division. Resolve provenance before use.
fn calculate(
    program: &str,
    visible: &[Excerpt],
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

    fn sample() -> RetrievedPassage {
        RetrievedPassage {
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
        }
    }

    #[test]
    fn replay_offsets_preserve_unicode_whitespace_and_sentence_boundaries() -> Result<(), String> {
        let mut row = sample();
        row.text = format!("  {}.  \n  mục thứ hai.  ", "é".repeat(290));
        row.char_start = 31;
        let chars: Vec<_> = row.text.chars().collect();
        let parts = excerpts(std::slice::from_ref(&row));
        assert_eq!(parts.len(), 2);
        for part in parts {
            let start = usize::try_from(part.start - row.char_start).map_err(|e| e.to_string())?;
            assert_eq!(
                chars
                    .get(start..start + part.text.chars().count())
                    .ok_or("range")?
                    .iter()
                    .collect::<String>(),
                part.text
            );
        }
        Ok(())
    }

    #[test]
    fn reference_window_consumes_overlap_once_and_rejects_gaps() -> Result<(), String> {
        let a = RetrievedPassage {
            text: "A魚BC".into(),
            char_start: 0,
            char_end: 4,
            ..sample()
        };
        let b = RetrievedPassage {
            text: "BCdé".into(),
            char_start: 2,
            char_end: 6,
            ..sample()
        };
        let range = 1..6;
        let parts = paragraphs(&[a.clone(), b], vec![range.clone()]).ok_or("missing interval")?;
        assert_eq!(
            parts.iter().map(|s| s.text.as_str()).collect::<String>(),
            "魚BCdé"
        );
        assert!(paragraphs(&[a], vec![range]).is_none());
        Ok(())
    }

    #[test]
    fn lookup_delivery_excludes_truncated_matches_and_old_context() {
        let page = LookupPage {
            operation: "grep".into(),
            matches: 23,
            available_unseen: 20,
            page_size: 16,
        };
        assert_eq!(page.counts(32), (16, 16));
        assert_eq!(page.counts(12), (12, 12));
        assert!(page.feedback(12).contains("8 unseen matches remain"));
        let mixed = LookupPage {
            available_unseen: 3,
            ..page
        };
        assert_eq!(mixed.counts(32), (16, 3));
        let empty = LookupPage {
            matches: 0,
            available_unseen: 0,
            page_size: 0,
            ..mixed
        };
        assert_eq!(empty.counts(20), (0, 0));
    }

    #[test]
    fn programs_bind_whole_operands_and_fail_closed() {
        let rows = [sample()];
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
