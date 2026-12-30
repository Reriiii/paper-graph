//! List coverage in a complete, single-paper Chat turn.
use super::evidence::{Excerpt, Proposal};
use search::hybrid::query_terms;

pub(super) const CHECK: &str = "\nFor a list, use the detailed description. Identify each requested category, the specific behavior it denotes and any conditions that apply only to a subset. For variants check the exact system names and all independent experimental dimensions. Do not add a total unless asked. A broad label alone is incomplete when the paper specifies what happens. Examples alone cannot establish a full list. Cite the detailed evidence. Exclude unrelated details.";

pub(super) fn requested(q: &str) -> bool {
    let q = q.trim().to_lowercase();
    if [
        "example",
        "such as",
        "some ",
        "ví dụ",
        "một số",
        "chẳng hạn",
        "how many",
        "bao nhiêu",
        "best ",
        "highest ",
        "lowest ",
        " nhất",
    ]
    .iter()
    .any(|s| q.contains(s))
    {
        return false;
    }
    q.starts_with("list ")
        || q.contains("liệt kê")
        || ((q.contains("các ") || q.contains("những "))
            && (q.contains(" nào") || q.contains(" là gì")))
        || (q.starts_with("which ") || q.starts_with("what "))
            && query_terms(&q).take(3).any(|term| {
                term == "information"
                    || term.len() > 3
                        && term.ends_with('s')
                        && !matches!(
                            term,
                            "does" | "this" | "was" | "corpus" | "analysis" | "bias" | "uses"
                        )
            })
}

fn variants(q: &str) -> bool {
    q.contains("variant") || q.contains("variation") || q.contains("biến thể")
}

fn example(text: &str) -> Option<usize> {
    [
        "e.g.",
        "for example",
        "such as ",
        " like ",
        "ví dụ",
        "chẳng hạn",
        " như ",
    ]
    .iter()
    .filter_map(|mark| text.find(mark))
    .min()
}

// Reserve a few slots for detailed descriptions, including text beyond the
// top passages. Leads are never citations until the reader chooses their IDs.
pub(super) fn prioritize<'a>(
    question: &str,
    multipart: bool,
    all: &'a [Excerpt<'a>],
    visible: &mut Vec<&'a Excerpt<'a>>,
) {
    let q = question.to_lowercase();
    // These requests already have dedicated evidence selection.
    if super::evidence::baseline(&q) || q.contains("dataset") || q.contains("bộ dữ liệu") {
        return;
    }
    let terms: Vec<_> = query_terms(&q)
        .filter(|w| {
            w.len() >= 3
                && !matches!(
                    *w,
                    "does" | "were" | "they" | "their" | "các" | "nào" | "được" | "những"
                )
        })
        .collect();
    let joined: Vec<_> = terms.windows(2).map(|pair| pair.concat()).collect();
    let variants = variants(&q);
    let mut best = Vec::new();
    for item in all.iter().filter(|e| e.row_id.is_none()) {
        let text = item.text.to_lowercase();
        if example(&text).is_some() {
            continue;
        }
        let comparison = text.contains("we compare ") || text.contains("we evaluate ");
        let method = multipart
            && [
                "we use ",
                "we used ",
                "we experimented with ",
                "chúng tôi sử dụng ",
            ]
            .iter()
            .any(|s| text.contains(s))
            && terms.iter().any(|term| {
                let noun = term.strip_suffix('s').unwrap_or(term);
                noun.len() >= 4
                    && (text.contains(noun)
                        || item
                            .row
                            .section
                            .as_ref()
                            .is_some_and(|s| s.to_lowercase().contains(noun)))
            });
        let compound = joined.iter().any(|pair| text.contains(pair));
        let explanation = terms.first().is_some_and(|term| text.contains(term))
            && [
                "due to ",
                "caused by ",
                "consist of ",
                "consists of ",
                "bao gồm ",
                "nguyên nhân ",
            ]
            .iter()
            .any(|m| text.contains(m));
        let enumeration = text.contains(": ")
            || text.contains(',') && (text.contains(" and ") || text.contains(" và "));
        if !method && !comparison && !enumeration && !compound && !explanation {
            continue;
        }
        let shared = terms.iter().filter(|w| text.contains(**w)).count();
        if shared == 0 && !method && !(variants && comparison) {
            continue;
        }
        let score = (
            method,
            compound || (variants && comparison) || explanation,
            shared,
        );
        let i = best.partition_point(|(s, _)| *s >= score);
        if i < 6 {
            best.insert(i, (score, item));
            best.truncate(6);
        }
    }
    let mut leads: Vec<&Excerpt<'_>> = Vec::new();
    // Give separate methods a slot before one passage's neighbors fill the window.
    if multipart {
        leads.extend(best.iter().map(|(_, item)| *item));
    }
    for (_, item) in best {
        // An enumeration can continue in the next overlapping passage.
        for e in all
            .iter()
            .skip(item.id.saturating_sub(2))
            .take(6)
            .filter(|e| {
                e.row_id.is_none()
                    && (e.row.passage_id == item.row.passage_id
                        || (e.id > item.id
                            && e.row.section == item.row.section
                            && e.row.char_start <= item.row.char_end))
            })
        {
            if leads.len() < 12 && !leads.iter().any(|prev| prev.id == e.id) {
                leads.push(e);
            }
        }
    }
    visible.retain(|e| !leads.iter().any(|lead| lead.id == e.id));
    visible.splice(..0, leads);
}

// shortcut: only enforce literal, counted lists of single names. Leave
// paraphrases and complex or qualified lists to semantic review.
fn missing_name(q: &str, text: &str, answer: &[&str]) -> bool {
    let Some((head, tail)) = text.split_once(':') else {
        return false;
    };
    let mut words = head.split_whitespace().rev();
    let Some(noun) = words.next() else {
        return false;
    };
    // A question restricted to e.g. one season can legitimately omit names.
    let mut request = query_terms(q);
    if request.next() != Some(noun)
        || request.any(|word| !head.split_whitespace().any(|w| w == word) && word != "were")
    {
        return false;
    }
    let n = match words.next() {
        Some("two" | "2") => 2,
        Some("three" | "3") => 3,
        Some("four" | "4") => 4,
        Some("five" | "5") => 5,
        _ => return false,
    };
    let tail = tail.trim().trim_end_matches('.');
    let names: Vec<_> = tail
        .split([',', ' '])
        .filter(|s| !s.is_empty() && *s != "and")
        .collect();
    names.len() == n
        && names.iter().all(|s| s.chars().all(char::is_alphanumeric))
        && names.iter().any(|s| answer.contains(s))
        && names.iter().any(|s| !answer.contains(s))
}

pub(super) fn incomplete(question: &str, proposal: &Proposal) -> bool {
    let q = question.to_lowercase();
    let claim = proposal.claim.to_lowercase();
    // A count of base models can differ from the number of configurations.
    if variants(&q)
        && !["total", "count", "tổng", "số lượng"]
            .iter()
            .any(|s| q.contains(s))
        && (claim.contains("tổng cộng")
            || claim.contains("tổng số")
            || claim.split(['.', ',', ')', '[']).any(|part| {
                let part = part.trim_end();
                part.ends_with(" in total") || part.ends_with(" models total")
            }))
    {
        return true;
    }
    let answer: Vec<_> = claim
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut examples = false;
    let mut direct = false;
    let summary = query_terms(&q)
        .next()
        .filter(|noun| noun.ends_with('s'))
        .map(|noun| format!("some {noun} "));
    for citation in &proposal.answer.citations {
        let text = citation.quote.to_lowercase();
        if missing_name(&q, &text, &answer) {
            return true;
        }
        // Keep the abbreviation inside its sentence.
        let text = text.replace("e.g.", "for example");
        for sentence in text.split(". ") {
            if summary.as_ref().is_some_and(|s| sentence.contains(s)) {
                examples = true;
                continue;
            }
            let marker = example(sentence);
            let (prefix, tail) = sentence.split_at(marker.unwrap_or(sentence.len()));
            let overlap = |s: &str| {
                query_terms(s).any(|w| answer.contains(&w) && !matches!(w, "và" | "các" | "là"))
            };
            direct |= overlap(prefix);
            examples |= overlap(tail);
        }
    }
    examples && !direct
}
