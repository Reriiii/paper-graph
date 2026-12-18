//! Direct inferences with independently checkable source evidence.
use crate::{count_difference::parse_count, prompt::AnswerSources, validate::ValidatedAnswer};
use domain::error::AppError;
use search::hybrid::RetrievedPassage;

pub(crate) fn needs_header(question: &str, row: &str) -> bool {
    if question.len() > 512 {
        return false;
    }
    let lower = question
        .trim()
        .trim_end_matches(['?', '.'])
        .to_ascii_lowercase();
    let text = row.to_ascii_lowercase();
    Growth::parse(&lower).is_some_and(|g| text.contains(g.metric) && !text.contains("yoy change"))
}

impl AnswerSources<'_> {
    pub(crate) fn verified_lookup(
        &self,
        question: &str,
    ) -> Result<Option<ValidatedAnswer>, AppError> {
        let Some(first) = self.passages.first() else {
            return Ok(None);
        };
        if question.len() > 512 || self.passages.iter().any(|p| p.paper_id != first.paper_id) {
            return Ok(None);
        }
        let lower = question
            .trim()
            .trim_end_matches(['?', '.'])
            .to_ascii_lowercase();
        let growth = Growth::parse(&lower);
        let role = leadership_question(&lower);
        if growth.is_none() && role.is_none() {
            return Ok(None);
        }
        let mut matched = None;
        for (index, passage) in self.passages.iter().enumerate() {
            let marker = format!("[S{}]", index + 1);
            let mut record = |answer: String, excerpt: &str| -> Result<bool, AppError> {
                if matched.is_some() {
                    return Ok(false);
                }
                let mut verified = self.validate(&answer)?;
                for citation in &mut verified.citations {
                    citation.quote = excerpt.chars().take(300).collect();
                }
                matched = Some(verified);
                Ok(true)
            };
            if let Some(change) = &growth {
                if let Some((answer, row)) = change.prove(&passage.text, &marker)
                    && !record(answer, row)?
                {
                    return Ok(Some(ValidatedAnswer::not_found()));
                }
            } else if let Some(role) = role {
                for line in passage.text.lines().map(str::trim) {
                    if let Some(name) = assigned_leader(line, role)
                        && !record(format!("{name} {marker}"), line)?
                    {
                        return Ok(Some(ValidatedAnswer::not_found()));
                    }
                }
            }
        }
        if matched.is_none()
            && let Some(change) = growth
        {
            for (i, row) in self.passages.iter().enumerate() {
                if !row.text.to_ascii_lowercase().contains(change.metric) {
                    continue;
                }
                for (j, header) in self.passages.iter().enumerate() {
                    let Some(joined) = overlap(header, row) else {
                        continue;
                    };
                    let marker = format!("[S{}, S{}]", i + 1, j + 1);
                    let Some((answer, excerpt)) = change.prove(&joined, &marker) else {
                        continue;
                    };
                    if !row.text.contains(excerpt) {
                        continue;
                    }
                    let Some(title) = header_excerpt(&header.text) else {
                        continue;
                    };
                    if matched.is_some() {
                        return Ok(Some(ValidatedAnswer::not_found()));
                    }
                    let mut verified = self.validate(&answer)?;
                    for citation in &mut verified.citations {
                        let quote = if citation.passage_id == Some(row.passage_id) {
                            excerpt
                        } else {
                            title
                        };
                        citation.quote = quote.chars().take(300).collect();
                    }
                    matched = Some(verified);
                }
            }
        }
        Ok(matched)
    }
}

fn overlap(header: &RetrievedPassage, row: &RetrievedPassage) -> Option<String> {
    if header.paper_id != row.paper_id
        || header.page_end != row.page_start
        || header.char_start >= row.char_start
        || header.char_end >= row.char_end
        || header.section != row.section
        || !header.text.to_ascii_lowercase().contains("yoy change")
    {
        return None;
    }
    let shared = usize::try_from(header.char_end.checked_sub(row.char_start)?).ok()?;
    if shared < 12 {
        return None;
    }
    let (cut, _) = row.text.char_indices().nth(shared)?;
    let (prefix, tail) = row.text.split_at_checked(cut)?;
    header
        .text
        .ends_with(prefix)
        .then(|| format!("{}{tail}", header.text))
}

fn header_excerpt(text: &str) -> Option<&str> {
    let start = text.to_ascii_lowercase().find("yoy change")?;
    let before = text.get(..start)?;
    let offset = before
        .char_indices()
        .rev()
        .nth(100)
        .map_or(0, |(pos, _)| pos);
    text.get(offset..)
}

fn leadership_question(query: &str) -> Option<&str> {
    let action = ["who ", "which person ", "which individual "]
        .into_iter()
        .find_map(|prefix| query.strip_prefix(prefix))?;
    ["led ", "leads ", "lead ", "is leading "]
        .into_iter()
        .find_map(|verb| action.strip_prefix(verb))
        .and_then(|object| match object {
            "this program" | "the program" => Some("Program"),
            "this project" | "the project" => Some("Project"),
            _ => None,
        })
}

fn assigned_leader<'a>(line: &'a str, role: &str) -> Option<&'a str> {
    if line.len() > 300 || line.contains(['[', ']', '<', '>', '|', ';']) {
        return None;
    }
    let rest = [
        "Lead Coordinator",
        "Program Director",
        "Project Leader",
        "Project Director",
    ]
    .into_iter()
    .filter(|label| *label == "Lead Coordinator" || label.starts_with(role))
    .find_map(|label| line.strip_prefix(label))?;
    let rest = rest.strip_prefix(": ").or_else(|| rest.strip_prefix(' '))?;
    let name = rest.split_once(',').map_or(rest, |(name, _)| name);
    if matches!(
        name,
        "Not Available" | "Not Assigned" | "Not Applicable" | "To Be"
    ) {
        return None;
    }
    let mut parts = name.split_whitespace();
    for _ in 0..2 {
        let part = parts.next()?;
        if !part.starts_with(char::is_uppercase) || !part.chars().all(char::is_alphabetic) {
            return None;
        }
    }
    parts.next().is_none().then_some(name)
}

struct Growth<'a> {
    metric: &'a str,
    old: String,
    new: String,
}

fn quarter(text: &str) -> Option<(u16, u16)> {
    let (q, year) = text.strip_prefix('q')?.split_once(" of ")?;
    let year = year.parse().ok()?;
    let q = q.parse().ok()?;
    ((2000..=2099).contains(&year) && (1..=4).contains(&q)).then_some((year, q))
}

impl<'a> Growth<'a> {
    fn parse(query: &'a str) -> Option<Self> {
        let rest = query.strip_prefix("by what percentage has ")?;
        let (metric, periods) = rest.split_once(" increased in ")?;
        if metric.is_empty()
            || metric.len() > 80
            || !metric.chars().all(|c| c.is_ascii_alphabetic() || c == ' ')
        {
            return None;
        }
        let (new, old) = periods.split_once(" compared to ")?;
        let (year, q) = quarter(new)?;
        if quarter(old)? != (year - 1, q) {
            return None;
        }
        Some(Self {
            metric,
            old: format!("{:02}q{q}", year - 2001),
            new: format!("{:02}q{q}", year - 2000),
        })
    }

    // Flattened reports often carry three quarters followed by a YoY column.
    // Require an ordered header and an entire positive, integer-valued row.
    fn prove<'s>(&self, source: &'s str, marker: &str) -> Option<(String, &'s str)> {
        let lower = source.to_ascii_lowercase();
        let (header, body) = lower.split_once("yoy change")?;
        if body.contains("yoy change") {
            return None;
        }
        let mut labels = header.split_whitespace().rev();
        let end = labels.next()?;
        let middle = labels.next()?;
        let start = labels.next()?;
        if start != self.old
            || end != self.new
            || !is_quarter(middle)
            || middle <= start
            || middle >= end
            || labels.next().is_some_and(is_quarter)
        {
            return None;
        }
        let (before, cells) = body.split_once(self.metric)?;
        if before.len() > 2048
            || cells.contains(self.metric)
            || !cells.starts_with(char::is_whitespace)
            || (!before.trim().is_empty()
                && !before.trim_end().ends_with('%')
                && !before.ends_with('\n'))
        {
            return None;
        }
        let mut row = cells.split_whitespace();
        let old = row.next()?;
        let base = parse_count(old)?;
        parse_count(row.next()?)?;
        let new = row.next()?;
        let current = parse_count(new)?;
        let printed = row.next()?;
        let percent = parse_count(printed.strip_suffix('%')?)?;
        if base == 0
            || current <= base
            || percent == 0
            || row.next().is_some_and(|w| w.starts_with(char::is_numeric))
        {
            return None;
        }
        // Round to the nearest whole percentage without floating point.
        let computed = (current - base).checked_mul(100)?.checked_add(base / 2)? / base;
        if computed != percent {
            return None;
        }
        let offset = source.len().checked_sub(cells.len())?;
        let length = cells.find('%')? + 1;
        let excerpt = source.get(offset.checked_sub(self.metric.len())?..offset + length)?;
        let answer =
            format!("{percent}% {marker}\n\n({new} − {old}) / {old} × 100 ≈ {percent}% {marker}");
        Some((answer, excerpt))
    }
}

pub(crate) fn is_quarter(label: &str) -> bool {
    matches!(
        label.as_bytes(),
        [b'0'..=b'9', b'0'..=b'9', b'q', b'1'..=b'4']
    )
}

#[cfg(test)]
mod tests {
    use crate::prompt::AnswerSources;
    use domain::ids::{PaperId, PassageId};
    use search::hybrid::RetrievedPassage;

    fn hit(text: &str) -> RetrievedPassage {
        RetrievedPassage {
            passage_id: PassageId::new(3),
            paper_id: PaperId::new(1),
            paper_title: "Report".into(),
            year: None,
            page_start: 3,
            page_end: 3,
            section: None,
            text: text.into(),
            char_start: 0,
            char_end: 200,
            score: 1.0,
            fts_rank: None,
            vector_rank: None,
            cosine: None,
        }
    }

    const REPORT: &str =
        include_str!("../../../fixtures/grounding/verified-evidence/sources/report.md");
    const GROWTH: &str =
        "By what percentage has gross sales increased in Q2 of 2022 compared to Q2 of 2021?";

    #[test]
    fn grounding_verify_periods_row_and_arithmetic() -> Result<(), Box<dyn std::error::Error>> {
        let hits = [hit(REPORT)];
        let sources = AnswerSources::new(&hits);
        let answer = sources
            .verified_lookup(GROWTH)?
            .ok_or("expected a verified calculation")?;
        assert!(answer.text.starts_with("25% [S1]"));
        assert!(answer.text.contains("800") && answer.text.contains("1,000"));
        let citation = answer.citations.first().ok_or("missing citation")?;
        assert!(citation.quote.contains("Gross sales 800 925 1,000 25%"));
        assert_eq!(citation.passage_id, Some(PassageId::new(3)));
        for invalid in [
            GROWTH.replace("2022", "2023"),
            GROWTH.replace("Q2", "Q4"),
            GROWTH.replace("increased", "decreased"),
            GROWTH.replace("gross sales", "sales"),
        ] {
            assert!(sources.verified_lookup(&invalid)?.is_none(), "{invalid}");
        }
        for invalid in [
            REPORT.replace("25%", "26%"),
            REPORT.replace("800", "0"),
            REPORT.replace("800", "- 800"),
            REPORT.replace("22Q2", "22Q3"),
            REPORT.replace("800", "999999999999999999999"),
            REPORT.replace("22Q1", "21Q2"),
            REPORT.replace("YoY", "QoQ"),
            REPORT.replace("Gross sales", "Adjusted Gross sales"),
            format!("{REPORT}\nGross sales 100 200 130 30%"),
        ] {
            assert!(
                AnswerSources::new(&[hit(&invalid)])
                    .verified_lookup(GROWTH)?
                    .is_none(),
                "{invalid}"
            );
        }
        Ok(())
    }

    #[test]
    fn grounding_join_only_overlapping_table_evidence() -> Result<(), Box<dyn std::error::Error>> {
        let shared = "Fees 230 350 460 100%";
        let mut header = hit(&format!("21Q2 22Q1 22Q2 YoY Change {shared}"));
        header.passage_id = PassageId::new(2);
        header.char_end = i64::try_from(header.text.chars().count())?;
        let mut row = hit(&format!("{shared} Gross sales 800 925 1,000 25%"));
        row.char_start = header.char_end - i64::try_from(shared.len())?;
        row.char_end = row.char_start + i64::try_from(row.text.chars().count())?;
        let hits = [row.clone(), header.clone()];
        let answer = AnswerSources::new(&hits)
            .verified_lookup(GROWTH)?
            .ok_or("missing joint proof")?;
        assert!(answer.text.starts_with("25% [S1, S2]"));
        assert!(
            answer
                .citations
                .iter()
                .any(|c| c.marker == "S1" && c.quote.starts_with("Gross sales"))
        );
        assert!(
            answer
                .citations
                .iter()
                .any(|c| c.marker == "S2" && c.quote.contains("YoY Change"))
        );
        for wrong in [
            RetrievedPassage {
                paper_id: PaperId::new(2),
                ..header.clone()
            },
            RetrievedPassage {
                page_end: 2,
                ..header.clone()
            },
            RetrievedPassage {
                char_end: row.char_start,
                ..header.clone()
            },
            RetrievedPassage {
                text: header.text.replace("Fees", "Loss"),
                ..header
            },
        ] {
            assert!(
                AnswerSources::new(&[row.clone(), wrong])
                    .verified_lookup(GROWTH)?
                    .is_none()
            );
        }
        Ok(())
    }

    #[test]
    fn grounding_verify_unique_assignment() -> Result<(), Box<dyn std::error::Error>> {
        let question = "Who led this program?";
        let answer = AnswerSources::new(&[hit(REPORT)])
            .verified_lookup(question)?
            .ok_or("expected role holder")?;
        assert_eq!(answer.text, "Iris Lane [S1]");
        assert!(
            answer
                .citations
                .first()
                .is_some_and(|c| c.quote.starts_with("Lead Coordinator Iris Lane"))
        );
        for other in [
            "Lead Authors Terry North",
            "Former Lead Coordinator Terry North",
            "Lead Coordinator Terry North and Iris Lane",
            "Project Director Iris Lane",
            "Lead Coordinator Not Assigned",
        ] {
            assert!(
                AnswerSources::new(&[hit(other)])
                    .verified_lookup(question)?
                    .is_none(),
                "{other}"
            );
        }
        let conflict = [hit(
            "Lead Coordinator Terry North\nProgram Director Iris Lane",
        )];
        let refusal = AnswerSources::new(&conflict)
            .verified_lookup(question)?
            .ok_or("conflicting assignment")?;
        assert!(refusal.citations.is_empty());
        assert!(
            AnswerSources::new(&[hit(REPORT)])
                .verified_lookup("Who led the Birch project?")?
                .is_none()
        );
        Ok(())
    }
}
