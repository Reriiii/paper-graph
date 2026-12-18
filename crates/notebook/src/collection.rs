//! Local operations on closed sets. A ranked prefix cannot prove completeness.
use crate::{prompt::AnswerSources, validate::ValidatedAnswer};
use domain::error::AppError;
use search::hybrid::RetrievedPassage;

mod table;

pub(crate) enum Plan {
    Table(table::TablePlan),
    Procedure(Vec<String>),
    Chapters(Selection),
}

pub(crate) enum Selection {
    Count,
    All,
    First(usize),
    Last(usize),
}

pub(crate) struct CheckedSet {
    pub passages: Vec<RetrievedPassage>,
    pub answer: ValidatedAnswer,
    pub value: String,
}

impl Plan {
    pub fn parse(question: &str) -> Option<Self> {
        if question.len() > 512 {
            return None;
        }
        if let Some(action) = crate::procedure::requested_action(question) {
            return Some(Self::Procedure(action));
        }
        let lower = question
            .trim()
            .trim_end_matches(['?', '.'])
            .to_ascii_lowercase();
        if let Some(table) = table::TablePlan::parse(&lower) {
            return Some(Self::Table(table));
        }
        let words = lower.split_whitespace().collect::<Vec<_>>();
        let selection = match words.as_slice() {
            [
                "how",
                "many",
                "chapters",
                "are",
                "in",
                "this" | "the",
                "report" | "document" | "book",
            ] => Selection::Count,
            [
                "how",
                "many",
                "chapters",
                "are",
                "there",
                "in",
                "this" | "the",
                "report" | "document" | "book",
            ]
            | [
                "how",
                "many",
                "chapters",
                "does",
                "this" | "the",
                "report" | "document" | "book",
                "have",
            ] => Selection::Count,
            _ => {
                let request = lower.strip_suffix(" in the table of contents")?;
                let request = request.strip_suffix(" listed").unwrap_or(request);
                let request = request
                    .strip_prefix("list ")
                    .or_else(|| request.strip_prefix("what are "))?;
                let request = request.strip_prefix("the ").unwrap_or(request);
                match request.split_whitespace().collect::<Vec<_>>().as_slice() {
                    ["all", "chapters"] | ["chapters"] => Selection::All,
                    ["first", n, "chapters"] => Selection::First(n.parse().ok()?),
                    ["last", n, "chapters"] => Selection::Last(n.parse().ok()?),
                    _ => return None,
                }
            }
        };
        Some(Self::Chapters(selection))
    }

    pub fn execute(
        &self,
        hits: &[RetrievedPassage],
        limit: usize,
    ) -> Result<Option<CheckedSet>, AppError> {
        let Some(segments) = Segment::assemble(hits) else {
            return Ok(None);
        };
        let mut matches = segments.iter().filter(|s| match self {
            Self::Procedure(action) => crate::procedure::matches(&s.text, action),
            Self::Table(plan) => s.text.lines().any(|line| plan.matches(line)),
            Self::Chapters(_) => s
                .text
                .lines()
                .any(|l| l.trim().eq_ignore_ascii_case("table of contents")),
        });
        let Some(segment) = matches.next() else {
            return Ok(None);
        };
        if matches.next().is_some() {
            return Ok(None);
        }
        let result = match self {
            Self::Procedure(action) => {
                crate::procedure::read(&segment.text, action).map(|(count, proof)| ResultSet {
                    value: count.to_string(),
                    proof,
                })
            }
            Self::Table(plan) => plan.read(&segment.text),
            Self::Chapters(selection) => chapters(&segment.text, selection),
        };
        let Some(result) = result else {
            return Ok(None);
        };
        segment.publish(result, limit)
    }
}

// Every witness must be a literal part of a stored passage. Synthetic
// whitespace between blocks only helps parse section boundaries.
#[derive(Default)]
struct Segment<'a> {
    text: String,
    passages: Vec<(usize, &'a RetrievedPassage)>,
}

struct ResultSet<'a> {
    value: String,
    proof: Vec<&'a str>,
}

impl<'a> Segment<'a> {
    fn assemble(hits: &'a [RetrievedPassage]) -> Option<Vec<Self>> {
        let mut segments = Vec::new();
        let mut group = Self::default();
        for hit in hits {
            if hit.char_end.checked_sub(hit.char_start)?
                != i64::try_from(hit.text.chars().count()).ok()?
            {
                return None;
            }
            let mut overlap = 0;
            if let Some((_, prev)) = group.passages.last() {
                if prev.paper_id != hit.paper_id
                    || hit.char_start <= prev.char_start
                    || hit.char_end <= prev.char_end
                {
                    return None;
                }
                let gap = hit.char_start.checked_sub(prev.char_end)?;
                if gap > 2 || hit.page_start > prev.page_end.saturating_add(1) {
                    segments.push(std::mem::take(&mut group));
                } else if gap >= 0 {
                    group.text.push_str(match gap {
                        1 => " ",
                        2 => "\n\n",
                        _ => "",
                    });
                } else {
                    overlap = hit
                        .text
                        .char_indices()
                        .nth(usize::try_from(gap.unsigned_abs()).ok()?)?
                        .0;
                    if !group.text.ends_with(hit.text.get(..overlap)?) {
                        return None;
                    }
                }
            }
            group
                .passages
                .push((group.text.len().checked_sub(overlap)?, hit));
            group.text.push_str(hit.text.get(overlap..)?);
        }
        segments.push(group);
        Some(segments)
    }

    fn publish(&self, result: ResultSet<'_>, limit: usize) -> Result<Option<CheckedSet>, AppError> {
        let mut passages = Vec::new();
        let mut quotes = Vec::new();
        let mut markers = Vec::new();
        if result.value.contains(['[', ']']) || result.value.len() > 4096 || result.proof.is_empty()
        {
            return Ok(None);
        }
        for raw in result.proof {
            let quote = raw.trim();
            let mut occurrences = self.text.match_indices(quote);
            let Some((at, _)) = occurrences.next() else {
                return Ok(None);
            };
            if occurrences.next().is_some() || quote.is_empty() || quote.chars().count() > 300 {
                return Ok(None);
            }
            let Some((_, hit)) = self.passages.iter().find(|(start, hit)| {
                *start <= at
                    && hit
                        .text
                        .get(at - start..)
                        .is_some_and(|rest| rest.starts_with(quote))
            }) else {
                return Ok(None);
            };
            let slot = if let Some(index) = passages
                .iter()
                .position(|p: &RetrievedPassage| p.passage_id == hit.passage_id)
            {
                index + 1
            } else {
                if passages.len() >= limit.min(10) {
                    return Ok(None);
                }
                passages.push((*hit).clone());
                passages.len()
            };
            markers.push(format!("S{slot}"));
            quotes.push(quote);
        }
        let sources = AnswerSources::new(&passages);
        if sources.passages.len() != passages.len() {
            return Ok(None);
        }
        let mut answer =
            sources.validate(&format!("{} [{}].", result.value, markers.join(", ")))?;
        if answer.citations.len() != quotes.len() || !answer.flags.is_empty() {
            return Ok(None);
        }
        for (citation, quote) in answer.citations.iter_mut().zip(quotes) {
            citation.quote = quote.to_owned();
        }
        // Store all verified excerpts but show a single link per passage.
        let unique = (1..=passages.len())
            .map(|i| format!("S{i}"))
            .collect::<Vec<_>>();
        answer.text = format!("{} [{}].", result.value, unique.join(", "));
        Ok(Some(CheckedSet {
            passages,
            answer,
            value: result.value,
        }))
    }
}

fn chapters<'a>(text: &'a str, selection: &Selection) -> Option<ResultSet<'a>> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    let start = lines.find(|line| line.eq_ignore_ascii_case("table of contents"))?;
    let heading = loop {
        let line = lines.next()?;
        if line.eq_ignore_ascii_case("chapters") {
            break line;
        }
        // Front matter must itself be a contents entry.
        if !line.contains("...") || line.starts_with(char::is_numeric) {
            return None;
        }
    };
    let mut proof = vec![start, heading];
    let mut titles = Vec::new();
    let mut last_page = 0;
    loop {
        let mut line = lines.next()?;
        if line.to_ascii_lowercase().starts_with("appendix ")
            || line.eq_ignore_ascii_case("references")
            || line.eq_ignore_ascii_case("appendices")
        {
            proof.push(line.split_once("...").map_or(line, |(key, _)| key));
            break;
        }
        while !line.is_empty() {
            let (label, after) = line.split_once("...")?;
            let pages = after.trim_start_matches('.').trim_start();
            let end = pages.find(char::is_whitespace).unwrap_or(pages.len());
            let (page, tail) = pages.split_at_checked(end)?;
            let page = page.parse::<usize>().ok()?;
            if page <= last_page {
                return None;
            }
            last_page = page;
            let record = line.get(..line.len().checked_sub(tail.len())?)?;
            line = tail.trim_start();
            if titles.is_empty() && label.trim().eq_ignore_ascii_case("executive summary") {
                continue;
            }
            let (ordinal, title) = label.split_once(". ")?;
            let title = title.trim();
            if ordinal.parse::<usize>().ok()? != titles.len() + 1
                || titles.len() >= 64
                || title.is_empty()
                || title.contains("...")
            {
                return None;
            }
            titles.push(title);
            proof.push(record);
        }
    }
    if titles.is_empty() {
        return None;
    }
    let value = match selection {
        Selection::Count => titles.len().to_string(),
        Selection::All => titles.join("; "),
        Selection::First(n) => titles.get(..*n)?.join("; "),
        Selection::Last(n) => titles.get(titles.len().checked_sub(*n)?..)?.join("; "),
    };
    (!value.is_empty()).then_some(ResultSet { value, proof })
}
