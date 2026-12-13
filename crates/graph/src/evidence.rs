//! Best-effort in-text citation evidence, excluding the bibliography.
use crate::matching::surname;
use domain::{enums::ReferenceSource, ids::PassageId};
use store::{authors::normalize_name, passages::Passage, references::Reference};

fn author_year(r: &Reference) -> Option<(String, i32)> {
    Some((surname(r.parsed_first_author.as_deref()?)?, r.parsed_year?))
}

/// Locate a numeric or unambiguous author-year citation in the body of a paper.
/// OpenAlex work order alone cannot establish the numbering of a printed reference list.
pub fn locate(
    r: &Reference,
    references: &[Reference],
    passages: &[Passage],
) -> Option<(PassageId, String)> {
    if r.source != ReferenceSource::Parsed {
        return None;
    }
    let numeric = format!("[{}]", r.ordinal);
    let author = author_year(r).filter(|pair| {
        !references
            .iter()
            .any(|other| other.id != r.id && author_year(other).as_ref() == Some(pair))
    });
    for p in passages.iter().filter(|p| !p.is_reference) {
        let marker = p.text.find(&numeric).or_else(|| {
            let (name, year) = author.as_ref()?;
            let year = year.to_string();
            p.text.match_indices(&year).find_map(|(i, _)| {
                let prefix = p.text.get(..i)?;
                if !p.text.get(i..)?.strip_prefix(&year)?.starts_with(')') {
                    return None;
                }
                let prefix = prefix.trim_end_matches([' ', ',', '(']);
                let prefix = prefix.strip_suffix(" et al.").unwrap_or(prefix);
                let word = prefix.rsplit([' ', '(', '\n']).next()?;
                (normalize_name(word) == *name).then_some(prefix.len().saturating_sub(word.len()))
            })
        });
        if let Some(i) = marker {
            let before = p.text.get(..i)?.rsplit(['.', '?', '!', '\n']).next()?;
            let after = p.text.get(i..)?;
            let after = after
                .split_inclusive(['.', '?', '!', '\n'])
                .find(|s| !s.is_empty())?;
            let after = if after.ends_with(" et al.") {
                let rest = p
                    .text
                    .get(i..)?
                    .get(after.len()..)?
                    .split_inclusive(['.', '?', '!', '\n'])
                    .next()?;
                format!("{after}{rest}")
            } else {
                after.into()
            };
            let text = format!("{before}{after}");
            if text.len() <= 2000 {
                return Some((p.id, text.trim().into()));
            }
        }
    }
    None
}
