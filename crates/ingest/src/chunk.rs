//! Section-aware passage splitting for page citations and retrieval.

use extract::pdf::{BlockKind, ExtractedDocument, Limits};
use store::passages::{MAX_PASSAGES_PER_PAPER, NewPassage};
use thiserror::Error;

/// Approximate token budgets and the per-paper passage limit.
#[derive(Debug, Clone, Copy)]
pub struct ChunkConfig {
    /// Maximum estimated tokens per passage. Zero is treated as one.
    pub target_tokens: usize,
    /// Desired shared context, reduced to fit fresh text. Values at or above
    /// the target disable overlap.
    pub overlap_tokens: usize,
    /// Maximum passage count, subject to the store's hard limit.
    pub max_passages: usize,
}

impl Default for ChunkConfig {
    fn default() -> Self {
        Self {
            target_tokens: 350,
            overlap_tokens: 50,
            max_passages: MAX_PASSAGES_PER_PAPER,
        }
    }
}

/// A failure to produce an indexable batch for one paper.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChunkError {
    /// The passage count or the space needed for repeated headings exceeds the budget.
    #[error("This paper is too long to index.")]
    TooManyPassages,
    /// Extracted pages must be one-based and in reading order.
    #[error("This paper has invalid page numbers.")]
    InvalidPages,
}

/// Estimate English tokens as Unicode scalar values divided by four, rounded up.
pub fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4)
}

const SEPARATOR: &str = "\n\n";

/// Reproduce the text addressed by passage offsets, preserving every block verbatim.
///
/// Exactly two newlines separate successive blocks, even across page boundaries.
/// Offsets are zero-based Unicode scalar counts (Rust `char`), with exclusive ends.
pub fn full_text(doc: &ExtractedDocument) -> String {
    let mut text = String::new();
    let blocks = doc.pages.iter().flat_map(|page| &page.blocks);
    let prose = blocks
        .clone()
        .filter(|block| block.kind != BlockKind::ImageRegion);
    let images = blocks.filter(|block| block.kind == BlockKind::ImageRegion);
    for (i, block) in prose.chain(images).enumerate() {
        if i != 0 {
            text.push_str(SEPARATOR);
        }
        text.push_str(&block.text);
    }
    text
}

/// Find the first body heading after the bibliography in the canonical text offsets.
#[must_use]
pub fn body_after_references(doc: &ExtractedDocument) -> Option<(i64, &str)> {
    let (offset, _, text) = bibliography_end(doc)?;
    Some((offset, text))
}

fn bibliography_end(doc: &ExtractedDocument) -> Option<(i64, (u32, usize), &str)> {
    let start = doc.reference_start.as_ref()?;
    let mut offset = 0_i64;
    for page in &doc.pages {
        for (index, block) in page.blocks.iter().enumerate() {
            if block.kind == BlockKind::ImageRegion {
                continue;
            }
            let position = (page.number, index);
            if position > (start.page, start.block)
                && matches!(block.kind, BlockKind::Heading { .. })
                && extract::references::ends_section(&block.text)
            {
                return Some((offset, position, &block.text));
            }
            offset = offset
                .checked_add(i64::try_from(block.text.chars().count()).ok()?)?
                .checked_add(2)?;
        }
    }
    None
}

/// Split a paper into overlapping passages with offsets into [`full_text`].
///
/// A heading begins a new section and is itself searchable. The reference
/// boundary also resets overlap, even without a heading. Keep two-page
/// continuations but never cite an intervening page without prose.
///
/// # Errors
/// Returns [`ChunkError::InvalidPages`] for zero or decreasing page numbers,
/// or [`ChunkError::TooManyPassages`] if the count exceeds the configured
/// or store limit, or copied headings exceed the default extraction byte budget.
pub fn chunk(doc: &ExtractedDocument, config: &ChunkConfig) -> Result<Vec<NewPassage>, ChunkError> {
    let mut batch = Batch {
        config,
        passages: Vec::new(),
        heading_bytes_left: Limits::default().max_text_bytes,
    };
    let mut section = Section::default();
    let mut previous_page = 0;
    let mut previous_isolated = false;
    let mut first_page = None;
    let reference_end = bibliography_end(doc).map(|(_, position, _)| position);
    for page in &doc.pages {
        if page.number == 0 || page.number < previous_page {
            return Err(ChunkError::InvalidPages);
        }
        previous_page = page.number;
        for (index, block) in page.blocks.iter().enumerate() {
            if block.kind == BlockKind::ImageRegion {
                continue;
            }
            let heading = matches!(block.kind, BlockKind::Heading { .. });
            let boxed_url = block.kind == BlockKind::BoxedUrl;
            let isolated = boxed_url
                || matches!(
                    block.kind,
                    BlockKind::Caption { .. }
                        | BlockKind::TableRow
                        | BlockKind::PairedRow
                        | BlockKind::ChartSeries
                        | BlockKind::Equation
                );
            let position = (page.number, index);
            let reference = doc
                .reference_start
                .as_ref()
                .is_some_and(|start| position >= (start.page, start.block))
                && reference_end.is_none_or(|end| position < end);
            // Bound the span from the first page with text, not the last
            // page visited. Image-only pages must not bridge two excerpts.
            let beyond_pair = page
                .number
                .saturating_sub(*first_page.get_or_insert(page.number))
                > 1;
            if beyond_pair
                || heading
                || isolated
                || previous_isolated
                || section.reference != reference
            {
                batch.append(&section)?;
                first_page = Some(page.number);
                section.base += section.chars.len();
                section.chars.clear();
                section.reference = reference;
                if heading {
                    section.title = match block.text.as_str() {
                        domain::dto::BOXED_URL_SECTION
                        | domain::dto::IMAGE_REGION_SECTION
                        | domain::dto::EQUATION_SECTION
                        | domain::dto::TABLE_ROW_SECTION
                        | domain::dto::VECTOR_SERIES_SECTION => None,
                        title => Some(title),
                    };
                }
            }
            section.boxed_url = boxed_url;
            section.derived = match block.kind {
                BlockKind::PairedRow => Some(domain::dto::TABLE_ROW_SECTION),
                BlockKind::Equation => Some(domain::dto::EQUATION_SECTION),
                BlockKind::ChartSeries if block.text.contains("\nPanel: ") => {
                    Some(domain::dto::VECTOR_SERIES_SECTION)
                }
                _ => None,
            };
            if !section.pages.is_empty() {
                section.chars.extend(SEPARATOR.chars());
            }
            if section.pages.last().is_none_or(|&(_, n)| n != page.number) {
                section
                    .pages
                    .push((section.base + section.chars.len(), page.number));
            }
            section.chars.extend(block.text.chars());
            previous_isolated = isolated;
        }
    }
    batch.append(&section)?;
    let mut end = section.base + section.chars.len();
    for (page, block) in doc.pages.iter().flat_map(|page| {
        page.blocks
            .iter()
            .filter(|block| block.kind == BlockKind::ImageRegion)
            .map(move |block| (i64::from(page.number), block))
    }) {
        if batch.passages.len() >= config.max_passages.min(MAX_PASSAGES_PER_PAPER) {
            return Err(ChunkError::TooManyPassages);
        }
        let start = if end != 0 {
            end.saturating_add(SEPARATOR.len())
        } else {
            end
        };
        end = start.saturating_add(block.text.chars().count());
        let offset = |n| i64::try_from(n).map_err(|_| ChunkError::TooManyPassages);
        batch.passages.push(NewPassage {
            ordinal: offset(batch.passages.len())?,
            page_start: page,
            page_end: page,
            char_start: offset(start)?,
            char_end: offset(end)?,
            section: Some(domain::dto::IMAGE_REGION_SECTION.to_owned()),
            text: block.text.clone(),
            is_reference: false,
        });
    }
    Ok(batch.passages)
}

#[derive(Default)]
struct Section<'a> {
    title: Option<&'a str>,
    boxed_url: bool,
    derived: Option<&'static str>,
    reference: bool,
    base: usize,
    chars: Vec<char>,
    // Global starts of all nonempty pages encountered so far.
    pages: Vec<(usize, u32)>,
}

impl Section<'_> {
    fn page_at(&self, offset: usize) -> Result<i64, ChunkError> {
        let count = self.pages.partition_point(|&(start, _)| start <= offset);
        self.pages
            .get(..count)
            .and_then(|pages| pages.last())
            .map(|&(_, n)| i64::from(n))
            .ok_or(ChunkError::InvalidPages)
    }
}

struct Batch<'a> {
    config: &'a ChunkConfig,
    passages: Vec<NewPassage>,
    // A malformed multi-megabyte heading must not be copied thousands of times.
    heading_bytes_left: usize,
}

impl Batch<'_> {
    fn append(&mut self, section: &Section<'_>) -> Result<(), ChunkError> {
        let target = if section.boxed_url {
            section.chars.len().max(1)
        } else {
            self.config.target_tokens.max(1).saturating_mul(4)
        };
        let overlap = if self.config.overlap_tokens < self.config.target_tokens {
            self.config.overlap_tokens.saturating_mul(4)
        } else {
            0
        };
        let chars = &section.chars;
        let mut end = 0;
        let mut start = 0;
        loop {
            let mut fresh = end;
            while chars.get(fresh).is_some_and(|c| c.is_whitespace()) {
                fresh += 1;
            }
            if fresh == chars.len() {
                return Ok(());
            }
            if self.passages.len() >= self.config.max_passages.min(MAX_PASSAGES_PER_PAPER) {
                return Err(ChunkError::TooManyPassages);
            }
            let desired = end.saturating_sub(overlap).max(start + 1);
            let continuing_word = end > 0 && fresh == end;
            start = if continuing_word {
                // Continuing an overlong word: there is no intervening word boundary.
                desired
            } else {
                word_start(chars, desired, end).unwrap_or(fresh)
            };
            let limit = start.saturating_add(target);
            let max = if continuing_word {
                limit
            } else {
                fresh.saturating_add(target)
            };
            end = passage_end(chars, fresh, limit, max);
            // Give a whole new sentence (or word) priority over shared context.
            if end > limit {
                start = word_start(chars, end - target, fresh).unwrap_or(fresh);
            }

            self.heading_bytes_left = self
                .heading_bytes_left
                .checked_sub(section.title.map_or(0, str::len))
                .ok_or(ChunkError::TooManyPassages)?;
            let offset = |n| i64::try_from(n).map_err(|_| ChunkError::TooManyPassages);
            self.passages.push(NewPassage {
                ordinal: offset(self.passages.len())?,
                page_start: section.page_at(section.base + start)?,
                page_end: section.page_at(section.base + end - 1)?,
                char_start: offset(section.base + start)?,
                char_end: offset(section.base + end)?,
                section: if section.boxed_url {
                    Some(domain::dto::BOXED_URL_SECTION.to_owned())
                } else if let Some(kind) = section.derived {
                    Some(kind.to_owned())
                } else {
                    section.title.map(str::to_owned)
                },
                text: chars
                    .get(start..end)
                    .ok_or(ChunkError::TooManyPassages)?
                    .iter()
                    .collect(),
                is_reference: section.reference,
            });
        }
    }
}

fn word_start(chars: &[char], from: usize, until: usize) -> Option<usize> {
    (from..until).find(|&i| {
        chars.get(i).is_some_and(|c| !c.is_whitespace())
            && chars
                .get(..i)
                .and_then(|prefix| prefix.last())
                .is_none_or(|c| c.is_whitespace())
    })
}

// Search at most one target's worth of new text. Prefer sentence endings,
// falling back to whole words, then scalar boundaries for unbroken strings.
fn passage_end(chars: &[char], fresh: usize, preferred: usize, max: usize) -> usize {
    let mut sentence = None;
    let mut word = None;
    let mut start = fresh;
    while start < max && start < chars.len() {
        let mut end = start;
        while end < max && chars.get(end).is_some_and(|c| !c.is_whitespace()) {
            end += 1;
        }
        if chars.get(end).is_some_and(|c| !c.is_whitespace()) {
            break;
        }
        if end <= preferred || word.is_none() {
            word = Some(end);
        }
        let mut next = end;
        while next < max && chars.get(next).is_some_and(|c| c.is_whitespace()) {
            next += 1;
        }
        if next == chars.len() || ends_sentence(chars, start, end, next) {
            if end > preferred {
                return sentence.unwrap_or(end);
            }
            sentence = Some(end);
        }
        start = next;
    }
    sentence.or(word).unwrap_or(max)
}

fn ends_sentence(chars: &[char], start: usize, end: usize, next: usize) -> bool {
    if !chars
        .get(next)
        .is_some_and(|c| c.is_uppercase() || c.is_numeric())
    {
        return false;
    }
    let Some(word) = chars.get(start..end) else {
        return false;
    };
    match word.last() {
        Some('!' | '?') => true,
        Some('.') => ![
            "e.g.", "i.e.", "al.", "Fig.", "Figs.", "Eq.", "Dr.", "Prof.", "vs.",
        ]
        .iter()
        .any(|abbr| word.iter().copied().eq(abbr.chars())),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use extract::pdf::{BlockRef, ExtractedPage, TextBlock, extract_pdf};
    use proptest::prelude::*;
    use std::path::Path;

    fn block(text: &str, heading: bool) -> TextBlock {
        TextBlock {
            text: text.to_owned(),
            kind: if heading {
                BlockKind::Heading { level: 1 }
            } else {
                BlockKind::Body
            },
        }
    }

    fn document(pages: Vec<Vec<TextBlock>>) -> ExtractedDocument {
        ExtractedDocument {
            page_count: pages.len() as u32,
            pages: (1..)
                .zip(pages)
                .map(|(number, blocks)| ExtractedPage { number, blocks })
                .collect(),
            ..Default::default()
        }
    }

    fn single(text: &str) -> ExtractedDocument {
        document(vec![vec![block(text, false)]])
    }

    #[test]
    fn only_generated_blocks_get_visual_evidence_sections() -> Result<(), ChunkError> {
        let doc = document(vec![vec![
            block(domain::dto::BOXED_URL_SECTION, true),
            block("URL in orange box:\nhttps://example.org/ordinary", false),
            block(domain::dto::IMAGE_REGION_SECTION, true),
            block("Original PDF image region 1.", false),
            TextBlock {
                kind: BlockKind::BoxedUrl,
                text: "URL in orange box:\nhttps://example.org/boxed".into(),
            },
        ]]);
        let passages = chunk(&doc, &ChunkConfig::default())?;
        let evidence: Vec<_> = passages
            .iter()
            .filter_map(|p| {
                p.section
                    .as_deref()
                    .map(|section| (section, p.text.as_str()))
            })
            .collect();
        assert_eq!(
            evidence,
            [(
                domain::dto::BOXED_URL_SECTION,
                "URL in orange box:\nhttps://example.org/boxed"
            )]
        );
        Ok(())
    }

    #[test]
    fn vector_series_origin_cannot_be_forged_by_printed_headings() -> Result<(), ChunkError> {
        let doc = document(vec![vec![
            block(domain::dto::VECTOR_SERIES_SECTION, true),
            block("Figure 1: forged\nPanel: fake", false),
            TextBlock {
                text: "Figure 1: data\nPanel: actual".into(),
                kind: BlockKind::ChartSeries,
            },
            block("Body text", false),
        ]]);
        let chunks = chunk(&doc, &ChunkConfig::default())?;
        let tagged: Vec<_> = chunks
            .iter()
            .filter(|c| c.section.as_deref() == Some(domain::dto::VECTOR_SERIES_SECTION))
            .collect();
        assert_eq!(tagged.len(), 1);
        assert!(tagged[0].text.contains("actual"));
        Ok(())
    }

    #[test]
    fn captions_and_labelled_rows_keep_their_own_citation_ranges() -> Result<(), ChunkError> {
        let doc = document(vec![
            vec![
                block("Results", true),
                block("A preceding page of results.", false),
            ],
            vec![
                TextBlock {
                    text: "Figure 2: Samples of nested fractions".into(),
                    kind: BlockKind::Caption { table: false },
                },
                TextBlock {
                    text: "Table 3: Nesting depth\nModel: Cedar | N3: 34.08".into(),
                    kind: BlockKind::TableRow,
                },
                block("A separate observation about the method.", false),
            ],
        ]);
        let cfg = ChunkConfig::default();
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        assert!(
            passages
                .iter()
                .any(|hit| hit.text == "Figure 2: Samples of nested fractions"
                    && hit.page_start == 2
                    && hit.page_end == 2)
        );
        assert!(passages.iter().any(|hit| hit.text
            == "Table 3: Nesting depth\nModel: Cedar | N3: 34.08"
            && hit.page_start == 2
            && hit.page_end == 2));
        Ok(())
    }

    #[test]
    fn appendix_after_references_is_indexed_as_body() -> Result<(), ChunkError> {
        let mut doc = document(vec![
            vec![
                block("Main evidence", false),
                block("References", true),
                block("Citation A", false),
            ],
            vec![
                block("Appendix A", true),
                block("Nested examples reached 92.65 percent.", false),
            ],
        ]);
        doc.reference_start = Some(BlockRef { page: 1, block: 1 });
        let passages = chunk(&doc, &ChunkConfig::default())?;
        assert!(
            passages
                .iter()
                .any(|passage| passage.is_reference && passage.text.contains("Citation A"))
        );
        assert!(passages.iter().any(|passage| !passage.is_reference
            && passage.text.contains("92.65")
            && Some((passage.char_start, "Appendix A")) == body_after_references(&doc)));
        Ok(())
    }

    fn config(target_tokens: usize, overlap_tokens: usize) -> ChunkConfig {
        ChunkConfig {
            target_tokens,
            overlap_tokens,
            ..Default::default()
        }
    }

    fn check(doc: &ExtractedDocument, cfg: &ChunkConfig, passages: &[NewPassage]) {
        let canonical = full_text(doc);
        let chars: Vec<_> = canonical.chars().collect();
        let mut covered = vec![false; chars.len()];
        // Independently map each source block to its canonical character range.
        let mut blocks = Vec::new();
        let mut offset = 0;
        let mut heading = None;
        for page in &doc.pages {
            for (index, block) in page.blocks.iter().enumerate() {
                if block.kind == BlockKind::ImageRegion {
                    continue;
                }
                if matches!(block.kind, BlockKind::Heading { .. }) {
                    heading = Some((offset, block.text.as_str()));
                }
                let reference = doc.reference_start.as_ref().is_some_and(|r| {
                    page.number > r.page || (page.number == r.page && index >= r.block)
                });
                let end = offset + block.text.chars().count();
                blocks.push((offset..end, i64::from(page.number), heading, reference));
                offset = end + 2;
            }
        }
        for page in &doc.pages {
            for block in page
                .blocks
                .iter()
                .filter(|block| block.kind == BlockKind::ImageRegion)
            {
                let end = offset + block.text.chars().count();
                blocks.push((
                    offset..end,
                    i64::from(page.number),
                    Some((offset, domain::dto::IMAGE_REGION_SECTION)),
                    false,
                ));
                offset = end + 2;
            }
        }
        assert!(passages.len() <= MAX_PASSAGES_PER_PAPER.min(cfg.max_passages));
        for (ordinal, p) in passages.iter().enumerate() {
            assert_eq!(p.ordinal, ordinal as i64);
            assert!(
                1 <= p.page_start
                    && p.page_start <= p.page_end
                    && p.page_end <= i64::from(doc.page_count)
            );
            assert!(0 <= p.char_start && p.char_start < p.char_end);
            let range = p.char_start as usize..p.char_end as usize;
            let mut section = None;
            let mut pages = None;
            for (span, page, heading, reference) in &blocks {
                if span.is_empty() || span.end <= range.start || span.start >= range.end {
                    continue;
                }
                assert_eq!(section.get_or_insert(*heading), heading);
                assert_eq!(p.section.as_deref(), heading.map(|(_, title)| title));
                assert_eq!(p.is_reference, *reference);
                pages.get_or_insert((*page, *page)).1 = *page;
            }
            assert_eq!(pages, Some((p.page_start, p.page_end)));
            assert!(!p.text.trim().is_empty());
            assert!(estimate_tokens(&p.text) <= cfg.target_tokens);
            assert_eq!(
                chars
                    .get(range.clone())
                    .map(|s| s.iter().collect::<String>())
                    .as_ref(),
                Some(&p.text)
            );
            if let Some(span) = covered.get_mut(range) {
                span.fill(true);
            }
        }
        assert!(
            chars
                .iter()
                .zip(covered)
                .all(|(c, seen)| seen || c.is_whitespace())
        );
    }

    #[test]
    fn grounding_sparse_pages_do_not_invent_citation_coverage() -> Result<(), ChunkError> {
        let doc = document(vec![
            vec![block("Résumé", true), block("Alpha", false)],
            vec![block("Beta", false)],
            vec![block("Gamma", false)],
            vec![],
            vec![block("Delta", false)],
        ]);
        let cfg = ChunkConfig::default();
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        assert_eq!(
            passages
                .iter()
                .map(|p| (p.page_start, p.page_end))
                .collect::<Vec<_>>(),
            [(1, 2), (3, 3), (5, 5)]
        );
        assert!(
            passages
                .iter()
                .all(|p| p.section.as_deref() == Some("Résumé"))
        );
        Ok(())
    }

    #[test]
    fn headings_and_unlabelled_reference_boundary_reset_overlap() -> Result<(), ChunkError> {
        let mut doc = document(vec![
            vec![
                block("  pre", false),
                block("Intro", true),
                block("caf\u{e9}", false),
            ],
            vec![
                block("\u{1f52c} end", false),
                block("source", false),
                block("Notes", true),
            ],
        ]);
        doc.reference_start = Some(BlockRef { page: 2, block: 1 });
        assert_eq!(
            full_text(&doc),
            "  pre\n\nIntro\n\ncaf\u{e9}\n\n\u{1f52c} end\n\nsource\n\nNotes"
        );
        let cfg = ChunkConfig::default();
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        let actual: Vec<_> = passages
            .iter()
            .map(|p| {
                (
                    p.text.as_str(),
                    p.section.as_deref(),
                    p.page_start,
                    p.page_end,
                    p.is_reference,
                )
            })
            .collect();
        assert_eq!(
            actual,
            [
                ("pre", None, 1, 1, false),
                (
                    "Intro\n\ncaf\u{e9}\n\n\u{1f52c} end",
                    Some("Intro"),
                    1,
                    2,
                    false
                ),
                ("source", Some("Intro"), 2, 2, true),
                ("Notes", Some("Notes"), 2, 2, true),
            ]
        );
        Ok(())
    }

    #[test]
    fn sentences_pack_without_breaking_abbreviations() -> Result<(), ChunkError> {
        for phrase in ["See Fig. 22!", "Lee et al. Agree?", "Try e.g. Alpha."] {
            let doc = single(&format!("Before. {phrase} Afterwards."));
            let cfg = config(estimate_tokens(phrase) + 1, 0);
            let passages = chunk(&doc, &cfg)?;
            check(&doc, &cfg, &passages);
            assert!(passages.iter().any(|p| p.text.contains(phrase)));
        }
        let passages = chunk(&single("One? Two! Three. Four."), &config(3, 0))?;
        assert_eq!(
            passages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
            ["One? Two!", "Three. Four."]
        );
        Ok(())
    }

    #[test]
    fn consecutive_passages_share_a_sentence_when_it_fits() -> Result<(), ChunkError> {
        let doc = single("One. Two. Six. Ten.");
        let cfg = config(3, 1);
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        assert_eq!(
            passages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
            ["One. Two.", "Two. Six.", "Six. Ten."]
        );
        Ok(())
    }

    #[test]
    fn malformed_page_numbers_fail_before_storage() {
        let mut doc = single("Text");
        doc.pages.push(ExtractedPage {
            number: 0,
            blocks: vec![block("More", false)],
        });
        assert_eq!(
            chunk(&doc, &ChunkConfig::default()),
            Err(ChunkError::InvalidPages)
        );
    }

    #[test]
    fn long_sentence_overlaps_at_words() -> Result<(), ChunkError> {
        let doc = single(&"word ".repeat(1200));
        let cfg = ChunkConfig::default();
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        assert!(passages.len() > 3);
        for (left, right) in passages.iter().zip(passages.iter().skip(1)) {
            assert_eq!(estimate_tokens(&left.text), 350);
            assert_eq!(left.char_end - right.char_start, 199);
            assert!(left.text.ends_with("word") && right.text.starts_with("word"));
        }
        Ok(())
    }

    #[test]
    fn giant_word_splits_by_scalar_and_respects_limit() -> Result<(), ChunkError> {
        let doc = single(&"\u{1f52c}".repeat(2801));
        let mut cfg = config(350, 0);
        cfg.max_passages = 3;
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        assert_eq!(passages.len(), 3);
        let overlapping = chunk(&doc, &ChunkConfig::default())?;
        check(&doc, &ChunkConfig::default(), &overlapping);
        for (left, right) in overlapping.iter().zip(overlapping.iter().skip(1)) {
            assert_eq!(left.char_end - right.char_start, 200);
        }
        cfg.max_passages = 2;
        assert_eq!(chunk(&doc, &cfg), Err(ChunkError::TooManyPassages));
        Ok(())
    }

    #[test]
    fn skips_empty_documents_and_blank_blocks() -> Result<(), ChunkError> {
        for doc in [ExtractedDocument::default(), single(" \t\n ")] {
            assert!(chunk(&doc, &ChunkConfig::default())?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn synthetic_pdf_keeps_marker_pages() -> Result<(), Box<dyn std::error::Error>> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/pdf/generated/valid-3pages.pdf");
        let doc = extract_pdf(&path, &Limits::default())?;
        let cfg = config(16, 0);
        let passages = chunk(&doc, &cfg)?;
        check(&doc, &cfg, &passages);
        for (page, marker) in [
            (1, "PAGE ONE ALPHA"),
            (2, "PAGE TWO BETA"),
            (3, "PAGE THREE GAMMA"),
        ] {
            assert!(
                passages
                    .iter()
                    .any(|p| p.text.contains(marker) && (p.page_start, p.page_end) == (page, page))
            );
        }
        assert!(
            passages
                .iter()
                .any(|p| p.text.contains("References") && p.is_reference)
        );
        Ok(())
    }

    fn arbitrary_block() -> impl Strategy<Value = TextBlock> {
        let scalar = prop_oneof![
            any::<char>(),
            prop::sample::select(vec![' ', '\t', '.', '?', '!', 'A', '2'])
        ];
        (prop::collection::vec(scalar, 0..50), any::<bool>())
            .prop_map(|(chars, heading)| block(&chars.into_iter().collect::<String>(), heading))
    }

    proptest! {
        #[test]
        fn arbitrary_documents_cover_all_text(
            pages in prop::collection::vec(prop::collection::vec(arbitrary_block(), 0..6), 0..5),
            reference in prop::option::of((1u32..5, 0usize..5)),
            target in 1usize..25,
            overlap in 0usize..12,
        ) {
            let mut doc = document(pages);
            doc.reference_start = reference.map(|(page, block)| BlockRef { page, block });
            let cfg = config(target, overlap);
            let passages = chunk(&doc, &cfg)?;
            check(&doc, &cfg, &passages);
        }
    }
}
