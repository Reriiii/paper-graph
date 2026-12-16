//! Bounded, offline parsing of PDF bibliographies. Only identifiers are authoritative.

use std::time::{SystemTime, UNIX_EPOCH};

use domain::values::{ArxivId, Doi, Identifier, PublicationYear, parse_identifier};
use serde::{Deserialize, Serialize};

use crate::pdf::{BlockKind, ExtractedDocument};

const SECTION_BYTES: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 2_000;
const ENTRY_CHARS: usize = 2_000;
const TITLE_CHARS: usize = 500;

/// A reference as printed, with optional matching hints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedReference {
    /// Whitespace-normalized entry including its numeric marker, if present.
    pub raw_text: String,
    /// Normalized DOI.
    pub doi: Option<Doi>,
    /// Versionless arXiv identifier.
    pub arxiv_id: Option<ArxivId>,
    /// Probable title without surrounding quotes.
    pub title_guess: Option<String>,
    /// First author's probable surname.
    pub first_author_guess: Option<String>,
    /// Probable publication year.
    pub year_guess: Option<i32>,
}

/// Parse the bibliography in reading order, returning no entries for a missing section.
pub fn extract_references(doc: &ExtractedDocument) -> Vec<ParsedReference> {
    let Some(text) = reference_text(doc) else {
        return Vec::new();
    };
    split_entries(&text)
        .into_iter()
        .map(parse_normalized)
        .collect()
}

/// Collect up to one MiB after the reference heading, stopping before subsequent sections.
pub fn reference_text(doc: &ExtractedDocument) -> Option<String> {
    let start = doc.reference_start.as_ref()?;
    let mut text = String::new();
    let mut found = false;
    'pages: for page in &doc.pages {
        for (index, block) in page.blocks.iter().enumerate() {
            if !found {
                found = page.number == start.page && index == start.block;
                continue;
            }
            if block.kind == BlockKind::ImageRegion {
                continue;
            }
            if matches!(block.kind, BlockKind::Heading { .. }) && ends_section(&block.text) {
                break 'pages;
            }
            if !text.is_empty() {
                text.push('\n');
            }
            let remaining = SECTION_BYTES.saturating_sub(text.len());
            let end = block.text.floor_char_boundary(remaining);
            text.push_str(block.text.get(..end)?);
            if block.text.len() >= remaining {
                break 'pages;
            }
        }
    }
    found.then_some(text)
}

/// Whether an extracted heading closes the bibliography and resumes source text.
#[must_use]
pub fn ends_section(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let first = words.next().unwrap_or_default();
    let numbered = first.starts_with(|c: char| c.is_ascii_digit())
        || first
            .trim_end_matches('.')
            .chars()
            .all(|c| "IVX".contains(c))
        || first.trim_end_matches('.').len() == 1;
    let title = if numbered {
        words.next().unwrap_or_default()
    } else {
        first
    };
    if title.len() > 32 {
        return false;
    }
    match title
        .trim_end_matches([':', '.'])
        .to_ascii_lowercase()
        .as_str()
    {
        "appendix" | "appendices" | "supplement" | "supplementary" => true,
        "related" => {
            numbered
                && words.next().is_some_and(|s| s.eq_ignore_ascii_case("work"))
                && words.next().is_none()
        }
        "acknowledgments" | "acknowledgements" | "conclusion" | "conclusions" | "limitations"
        | "discussion" | "results" | "methods" | "experiments" | "introduction" | "abstract"
        | "background" | "method" | "approach" => numbered && words.next().is_none(),
        _ => false,
    }
}

// Consume only the marker, never a decimal or the beginning of a year.
fn marker(text: &str) -> Option<(char, u16, &str)> {
    let (digits, close) = match text.chars().next()? {
        '[' => (text.strip_prefix('[')?, ']'),
        '(' => (text.strip_prefix('(')?, ')'),
        _ => (text, '.'),
    };
    let n = digits
        .bytes()
        .take(4)
        .take_while(u8::is_ascii_digit)
        .count();
    let number = digits.get(..n)?.parse().ok()?;
    let rest = digits.get(n..)?.strip_prefix(close)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some((close, number, rest))
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for line in text.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let mut join = out.ends_with('-') && line.starts_with(char::is_lowercase);
        if join {
            out.pop();
            count -= 1;
        }
        for word in line.split_whitespace() {
            if !join && !out.is_empty() {
                if count + 1 >= ENTRY_CHARS {
                    return out;
                }
                out.push(' ');
                count += 1;
            }
            join = false;
            for c in word.chars() {
                out.push(c);
                count += 1;
                if count == ENTRY_CHARS {
                    return out;
                }
            }
        }
    }
    out
}

fn emit(entries: &mut Vec<String>, raw: &str) {
    let entry = normalize(raw);
    if entry.chars().take(20).count() == 20 {
        entries.push(entry);
    }
}

/// Split numbered or author-year references, retaining at most 2,000 entries of 20–2,000 characters.
pub fn split_entries(text: &str) -> Vec<String> {
    let text = text.trim();
    let mut entries = Vec::new();
    let mut start = 0;
    if let Some((style, 1, _)) = marker(text) {
        // PDF paragraphs may already have collapsed the line breaks between entries.
        let mut previous = 1;
        let mut boundary = false;
        let mut newline = false;
        for (i, c) in text.char_indices() {
            if boundary
                && !c.is_whitespace()
                && let Some((kind, n, rest)) = text.get(i..).and_then(marker)
                && kind == style
                && n > previous
                && n - previous <= 2
                && (newline || rest.trim_start().starts_with(char::is_uppercase))
            {
                emit(&mut entries, text.get(start..i).unwrap_or_default());
                if entries.len() == MAX_ENTRIES {
                    return entries;
                }
                previous = n;
                start = i;
            }
            boundary = c.is_whitespace();
            newline = boundary && (newline || c == '\n');
        }
    } else {
        let current = current_year();
        let mut has_year = false;
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim();
            let dated = year(trimmed, current).is_some();
            if has_year
                && looks_like_author(trimmed)
                && (dated
                    || text.get(offset..).is_some_and(|tail| {
                        tail.lines()
                            .skip(1)
                            .take(3)
                            .any(|s| year(s, current).is_some())
                    }))
            {
                emit(&mut entries, text.get(start..offset).unwrap_or_default());
                if entries.len() == MAX_ENTRIES {
                    return entries;
                }
                start = offset;
                has_year = false;
            }
            has_year |= dated;
            offset += line.len();
        }
    }
    emit(&mut entries, text.get(start..).unwrap_or_default());
    entries
}

// Count complete Gregorian years since the Unix epoch. The loop is bounded
// even for a bad system clock, and requires no calendar dependency.
fn current_year() -> i32 {
    let mut days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400;
    for y in 1970..=9999 {
        let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let length = if leap { 366 } else { 365 };
        if days < length {
            return y;
        }
        days -= length;
    }
    9999
}

fn initial(word: &str) -> bool {
    word.trim_end_matches('.')
        .split('.')
        .all(|part| part.chars().count() == 1 && part.starts_with(char::is_uppercase))
}

fn looks_like_author(line: &str) -> bool {
    if venue(line) {
        return false;
    }
    let mut words = line.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let Some(second) = words.next() else {
        return false;
    };
    first.starts_with(char::is_uppercase)
        && (initial(second.trim_end_matches(','))
            || (first.ends_with(',') && second.starts_with(char::is_uppercase))
            || (second.starts_with(char::is_uppercase)
                && (second.ends_with([',', '.'])
                    || words.next().is_some_and(|w| {
                        w == "and" || w == "&" || w.ends_with([',', '.']) || w.starts_with('(')
                    }))))
}

fn surname(text: &str) -> Option<&str> {
    let mut last = None;
    for (i, word) in text.split_whitespace().enumerate() {
        if matches!(word, "and" | "&" | "et")
            || word.starts_with(['(', '"', '“'])
            || word.starts_with(|c: char| c.is_ascii_digit())
        {
            break;
        }
        if i >= 4 {
            return None;
        }
        let name = word.trim_end_matches([',', '.']);
        if !initial(name) {
            if !name.starts_with(char::is_uppercase)
                || !name
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '’'))
            {
                return None;
            }
            last = Some(name);
            if word.ends_with('.') {
                break;
            }
        }
        if word.ends_with(',') {
            break;
        }
    }
    last
}

/// Find the first DOI and arXiv ID, requiring an arXiv cue for bare modern IDs.
pub fn identifiers(text: &str) -> (Option<Doi>, Option<ArxivId>) {
    let mut doi = None;
    let mut arxiv = None;
    let mut bare = None;
    let mut cue = false;
    for word in text.split_whitespace() {
        let token = word
            .trim_start_matches(['(', '[', '<', '"'])
            .trim_end_matches(['.', ',', ';', ')', ']', '>', '"']);
        let lower = token.to_ascii_lowercase();
        cue |= lower.contains("arxiv");
        let candidate = lower.strip_prefix("doi:").unwrap_or(&lower);
        let path = candidate
            .split_once("doi.org/")
            .map_or(candidate, |(_, path)| path);
        if let Some(rest) = path.strip_prefix("10.")
            && let Some((digits, _)) = rest.split_once('/')
            && (4..=9).contains(&digits.len())
            && let Ok(id) = parse_identifier(candidate)
        {
            match id {
                Identifier::Doi(value) => {
                    doi.get_or_insert(value);
                }
                Identifier::Arxiv(value) => {
                    arxiv.get_or_insert(value);
                }
            }
        } else if lower.starts_with("arxiv:") || lower.contains("arxiv.org/") {
            let id = lower.strip_prefix("arxiv.org/abs/").unwrap_or(&lower);
            arxiv = arxiv.or_else(|| ArxivId::parse(id).ok());
        } else if lower.contains('/') {
            arxiv = arxiv.or_else(|| ArxivId::parse(token).ok());
        } else if lower.starts_with(|c: char| c.is_ascii_digit()) {
            bare = bare.or_else(|| ArxivId::parse(token).ok());
        }
    }
    (doi, arxiv.or(bare.filter(|_| cue)))
}

// Whole tokens exclude page ranges, resolver URLs and dotted identifiers.
fn year(text: &str, current: i32) -> Option<(i32, Option<&str>)> {
    let mut result = None;
    let mut preferred = None;
    let mut previous = "";
    let mut remaining = text;
    while let Some(word) = remaining.split_whitespace().next() {
        remaining = remaining.trim_start().strip_prefix(word)?;
        let number = word
            .trim_start_matches('(')
            .trim_end_matches([')', '.', ',', ';', ':']);
        let number = number
            .strip_suffix(|c: char| c.is_ascii_lowercase())
            .unwrap_or(number);
        if number.len() == 4
            && let Ok(value) = number.parse()
            && PublicationYear::new(value, current).is_ok()
            && !previous.ends_with(['-', '–', '—'])
            && !remaining.trim_start().starts_with(['-', '–', '—'])
        {
            let after_author = word.starts_with('(')
                || ((previous.ends_with('.') || initial(previous)) && word.ends_with('.'));
            if after_author {
                preferred = Some((value, Some(remaining.trim_start())));
            } else {
                result = Some((value, None));
            }
        }
        previous = word;
    }
    preferred.or(result)
}

fn venue(text: &str) -> bool {
    [
        "In ",
        "Proceedings",
        "arXiv",
        "Journal",
        "Technical report",
        "doi:",
        "https://",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
        || text
            .get(..4)
            .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
}

fn title(text: &str, following_year: Option<&str>) -> Option<String> {
    let quoted = text.find(['"', '“']).and_then(|i| {
        let mut tail = text.get(i..)?.chars();
        let close = if tail.next()? == '“' { '”' } else { '"' };
        Some(tail.as_str().split_once(close)?.0)
    });
    let guess = if let Some(span) = quoted {
        span
    } else if let Some(tail) = following_year.filter(|s| !s.is_empty() && !venue(s)) {
        tail.split_once(". ").map_or(tail, |(sentence, _)| sentence)
    } else {
        // Work back from a venue boundary: periods in initials are common.
        surname(text)?;
        let mut sentences = text.split(". ").skip(1);
        let mut candidate = sentences.next()?;
        loop {
            let next = sentences.next()?;
            if venue(next) {
                break candidate;
            }
            candidate = next;
        }
    };
    let guess = guess.trim().trim_end_matches(['.', ',']);
    if venue(guess) || !guess.chars().any(char::is_alphabetic) {
        return None;
    }
    Some(guess.chars().take(TITLE_CHARS).collect())
}

/// Parse one entry, applying the same whitespace and length limits as the splitter.
pub fn parse_entry(raw: &str) -> ParsedReference {
    parse_normalized(normalize(raw))
}

fn parse_normalized(raw_text: String) -> ParsedReference {
    let text = marker(&raw_text).map_or(raw_text.as_str(), |(_, _, rest)| rest.trim_start());
    let (doi, arxiv_id) = identifiers(text);
    let date = year(text, current_year());
    ParsedReference {
        doi,
        arxiv_id,
        title_guess: title(text, date.and_then(|(_, tail)| tail)),
        first_author_guess: surname(text).map(str::to_owned),
        year_guess: date.map(|(value, _)| value),
        raw_text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{BlockRef, ExtractError, ExtractedPage, Limits, TextBlock, extract_pdf};
    use proptest::prelude::*;
    use std::path::Path;

    #[test]
    fn citations_across_styles() {
        for (raw, author, title, year, doi, arxiv) in [
            (
                "[1] Jimmy Lei Ba, Jamie Ryan Kiros, and Geoffrey E Hinton. Layer normalization. arXiv preprint arXiv:1607.06450, 2016.",
                "Ba",
                "Layer normalization",
                2016,
                None,
                Some("1607.06450"),
            ),
            (
                "Alec Radford, Karthik Narasimhan, Tim Salimans, and Ilya Sutskever. 2018. Improving language understanding with unsupervised learning. Technical report, OpenAI.",
                "Radford",
                "Improving language understanding with unsupervised learning",
                2018,
                None,
                None,
            ),
            (
                "[2] K. He, X. Zhang, S. Ren, and J. Sun, “Deep residual learning for image recognition,” in CVPR, 2016, pp. 1900–1999. doi: 10.1109/CVPR.2016.90.",
                "He",
                "Deep residual learning for image recognition",
                2016,
                Some("10.1109/cvpr.2016.90"),
                None,
            ),
            (
                "(3) García, Á. (2019). Data in 2020. Journal of Examples. https://doi.org/10.1234/ABC.2021);]",
                "García",
                "Data in 2020",
                2019,
                Some("10.1234/abc.2021"),
                None,
            ),
            (
                "4. Smith J & Doe A, \"A sample paper,\" 1999. https://arxiv.org/abs/hep-th/9901001v3.",
                "Smith",
                "A sample paper",
                1999,
                None,
                Some("hep-th/9901001"),
            ),
        ] {
            let r = parse_entry(raw);
            assert_eq!(r.first_author_guess.as_deref(), Some(author), "{raw}");
            assert_eq!(r.title_guess.as_deref(), Some(title), "{raw}");
            assert_eq!(r.year_guess, Some(year), "{raw}");
            assert_eq!(r.doi.as_ref().map(Doi::as_str), doi, "{raw}");
            assert_eq!(r.arxiv_id.as_ref().map(ArxivId::as_str), arxiv, "{raw}");
        }
    }

    #[test]
    fn identifiers_require_context_and_valid_shape() {
        for (text, expected) in [
            ("pages 1234.5678 and 2001.1234", None),
            ("arXiv preprint 2001.1234v1", Some("2001.1234")),
            ("arxiv.org/abs/2001.12345v2", Some("2001.12345")),
            ("hep-th/9901001", Some("hep-th/9901001")),
            ("pp. 2001.1234 hep-th/9901001", Some("hep-th/9901001")),
            ("doi:10.48550/arXiv.2001.12345", Some("2001.12345")),
            ("arXiv:1613.12345", None),
        ] {
            let r = parse_entry(text);
            assert_eq!(r.arxiv_id.as_ref().map(ArxivId::as_str), expected);
            assert_eq!(r.year_guess, None);
        }
        let r = parse_entry("unknown 1899 9999 pp. 1999-2000 doi:10.1234567890/BAD");
        assert!(r.year_guess.is_none() && r.doi.is_none());
        assert!(r.first_author_guess.is_none() && r.title_guess.is_none());
    }

    #[test]
    fn venue_and_year_boundaries_ignore_initials_and_page_ranges() {
        let parsed = parse_entry("1. Lee, J. A useful title. In ACL, 2017, pp. 2020 - 2021.");
        assert_eq!(parsed.title_guess.as_deref(), Some("A useful title"));
        assert_eq!(parsed.year_guess, Some(2017));
        let parsed = parse_entry("Smith J 2019. Another study. Technical report.");
        assert_eq!(parsed.title_guess.as_deref(), Some("Another study"));
    }

    #[test]
    fn numbered_lists_keep_continuations_and_skip_short_entries() {
        for (one, two) in [("[1]", "[2]"), ("1.", "2."), ("(1)", "(2)")] {
            let input = format!(
                "{one} A trans-\nformer cited  in [12] and\n[12] again. {two} A multi-\nLanguage paper from 2000."
            );
            assert_eq!(
                split_entries(&input),
                [
                    format!("{one} A transformer cited in [12] and [12] again."),
                    format!("{two} A multi- Language paper from 2000."),
                ]
            );
        }
        assert!(split_entries("[1] tiny\n[2] tiny").is_empty());
    }

    #[test]
    fn author_year_lines_can_wrap_before_or_after_the_year() {
        let input = "Smith, I. 2018. A trans-\nformer study.\nIn ACL.\n\nDoe J (2019). Another study.\nAlec Radford, Jamie Smith,\nand Alice Jones. 2020. A third paper.";
        assert_eq!(
            split_entries(input),
            [
                "Smith, I. 2018. A transformer study. In ACL.",
                "Doe J (2019). Another study.",
                "Alec Radford, Jamie Smith, and Alice Jones. 2020. A third paper."
            ]
        );
    }

    #[test]
    fn bibliography_stops_at_later_section() {
        let heading = |s: &str| TextBlock {
            text: s.into(),
            kind: BlockKind::Heading { level: 1 },
        };
        let body = |s: &str| TextBlock {
            text: s.into(),
            kind: BlockKind::Body,
        };
        let doc = ExtractedDocument {
            info: Default::default(),
            page_count: 2,
            reference_start: Some(BlockRef { page: 1, block: 1 }),
            pages: vec![
                ExtractedPage {
                    number: 1,
                    blocks: vec![
                        body("Intro"),
                        heading("References"),
                        heading("1. First author"),
                    ],
                },
                ExtractedPage {
                    number: 2,
                    blocks: vec![
                        body("remaining text"),
                        heading("Appendix A"),
                        body("ignored"),
                    ],
                },
            ],
        };
        assert_eq!(
            reference_text(&doc).as_deref(),
            Some("1. First author\nremaining text")
        );
        assert!(ends_section("IV. Conclusions"));
        assert!(ends_section("Supplementary material"));
        assert!(
            reference_text(&ExtractedDocument {
                reference_start: None,
                ..doc
            })
            .is_none()
        );
    }

    #[test]
    fn section_truncates_at_utf8_boundary() {
        let doc = ExtractedDocument {
            info: Default::default(),
            page_count: 1,
            reference_start: Some(BlockRef { page: 1, block: 0 }),
            pages: vec![ExtractedPage {
                number: 1,
                blocks: vec![
                    TextBlock {
                        text: "References".into(),
                        kind: BlockKind::Heading { level: 1 },
                    },
                    TextBlock {
                        text: "語".repeat(SECTION_BYTES / 3 + 1),
                        kind: BlockKind::Body,
                    },
                ],
            }],
        };
        assert_eq!(
            reference_text(&doc).map(|s| s.len()),
            Some(SECTION_BYTES - 1)
        );
    }

    #[test]
    fn synthetic_pdf_has_two_references() -> Result<(), ExtractError> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/pdf/generated/valid-3pages.pdf");
        let doc = extract_pdf(&path, &Limits::default())?;
        let entries = extract_references(&doc);
        assert_eq!(entries.len(), 2, "{entries:?}");
        assert_eq!(
            entries
                .first()
                .and_then(|r| r.doi.as_ref())
                .map(Doi::as_str),
            Some("10.99999/synthetic-alpha")
        );
        assert_eq!(
            entries
                .last()
                .and_then(|r| r.arxiv_id.as_ref())
                .map(ArxivId::as_str),
            Some("9912.99999")
        );
        Ok(())
    }

    #[test]
    fn bounded_even_for_dense_prefixes_and_multibyte_text() {
        let repeated = "10.1234/".repeat(SECTION_BYTES / 8);
        assert_eq!(split_entries(&repeated).len(), 1);
        assert_eq!(parse_entry(&repeated).raw_text.len(), ENTRY_CHARS);
        let long = format!("“{}” {}", "語".repeat(600), "🦀".repeat(3000));
        let r = parse_entry(&long);
        assert_eq!(r.raw_text.chars().count(), ENTRY_CHARS);
        assert_eq!(
            r.title_guess.unwrap_or_default().chars().count(),
            TITLE_CHARS
        );
        assert_eq!(
            split_entries(&"Smith, J. 2000. Another study.\n".repeat(2001)).len(),
            MAX_ENTRIES
        );
    }

    proptest! {
        #[test]
        fn arbitrary_text_is_bounded(s in any::<String>(), n in 0..3000usize) {
            let noisy = format!("[1] {s} 10.{}/語\n[2] arXiv:{s}", "9".repeat(n));
            for text in [s, noisy] {
                let entries = split_entries(&text);
                prop_assert!(entries.len() <= MAX_ENTRIES);
                for entry in &entries {
                    prop_assert!((20..=ENTRY_CHARS).contains(&entry.chars().count()));
                }
                for raw in entries.iter().chain(std::iter::once(&text)) {
                    let r = parse_entry(raw);
                    prop_assert!(r.raw_text.chars().count() <= ENTRY_CHARS);
                    prop_assert!(r.title_guess.is_none_or(|s| s.chars().count() <= TITLE_CHARS));
                }
            }
        }
    }
}
