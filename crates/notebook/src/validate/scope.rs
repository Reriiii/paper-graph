//! Conservative checks for single, direct lookups. A valid source ID alone
//! cannot tell us whether the draft answered the question that was asked.
use super::{AnswerSources, ValidatedAnswer, trailing_citations};

pub(crate) fn open_question(question: &str) -> bool {
    // A leading context phrase may precede alternatives separated by
    // commas. Stop at the first interrogative, including a binary one.
    for text in question.split(',') {
        let mut words = text.split_whitespace();
        match words
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "what" | "which" | "when" | "where" | "who" | "whose" | "why" | "list" | "name" => {
                return true;
            }
            "does" | "do" | "did" | "is" | "are" | "was" | "were" | "can" | "has" | "have"
            | "could" | "would" | "should" => return false,
            "how" => {
                return words
                    .next()
                    .is_some_and(|w| matches!(w.to_ascii_lowercase().as_str(), "many" | "much"));
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn binary(text: &str) -> bool {
    let text = text.trim_matches(|c: char| c.is_whitespace() || "*_`.,!?".contains(c));
    text.eq_ignore_ascii_case("yes") || text.eq_ignore_ascii_case("no")
}

fn title(word: &str) -> bool {
    word.chars().count() >= 3
        && word.split('-').all(|part| {
            part.starts_with(char::is_uppercase) && part.chars().skip(1).all(char::is_lowercase)
        })
}

pub(crate) fn contains_phrase(text: &str, phrase: &str) -> bool {
    !phrase.is_empty()
        && text.match_indices(phrase).any(|(start, _)| {
            let (before, rest) = text.split_at(start);
            !before.ends_with(char::is_alphanumeric)
                && rest
                    .strip_prefix(phrase)
                    .is_some_and(|after| !after.starts_with(char::is_alphanumeric))
        })
}

// A short affirmative inherits the relation in the question. These cues can
// veto a mismatch, but the reviewer still has to establish the whole claim.
pub(crate) fn affirmative_condition(question: &str, claim: &str, quote: &str) -> bool {
    const SHIFT: &[&str] = &[
        "cross-domain",
        "cross domain",
        "out-of-domain",
        "out of domain",
        "another domain",
        "different domain",
        "different domains",
        "unseen domain",
        "miền khác",
        "khác miền",
        "liên miền",
        "ngoài miền",
    ];
    const ADD: &[&str] = &[
        "add",
        "added",
        "adding",
        "addition",
        "incorporate",
        "incorporated",
        "incorporating",
        "integrate",
        "integrated",
        "integrating",
        "thêm",
        "tích hợp",
    ];
    const UNSUPPORTED: &[&str] = &[
        "no",
        "not",
        "never",
        "without",
        "future work",
        "plan to",
        "không",
        "chưa",
        "dự kiến",
    ];
    let first = claim
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .split([',', '.', '!', '?', ':', '—'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    if !matches!(first.as_str(), "yes" | "có" | "đúng") {
        return true;
    }
    let q = question.to_lowercase();
    let mentions = |text: &str, phrases: &[&str]| phrases.iter().any(|p| contains_phrase(text, p));
    let needs_domain = mentions(&q, SHIFT);
    let intervention = [
        "when incorporating ",
        "when adding ",
        "after adding ",
        "by incorporating ",
        "by adding ",
        "khi thêm ",
        "khi tích hợp ",
    ]
    .iter()
    .find_map(|prefix| q.split_once(prefix).map(|(_, target)| target));
    if !needs_domain && intervention.is_none() {
        return true;
    }
    quote
        .to_lowercase()
        .split(['.', '!', '?', ';', '\n'])
        .any(|sentence| {
            if (needs_domain && !mentions(sentence, SHIFT)) || mentions(sentence, UNSUPPORTED) {
                return false;
            }
            intervention.is_none_or(|target| {
                // Require the argument of the operation in that same sentence.
                let mut words = search::hybrid::query_terms(target)
                    .take_while(|w| !matches!(*w, "into" | "during" | "không" | "vào"))
                    .filter(|w| w.chars().count() >= 2)
                    .take(2)
                    .peekable();
                mentions(sentence, ADD)
                    && words.peek().is_some()
                    && words.all(|word| contains_phrase(sentence, word))
            })
        })
}

// Require a single explicit name or capitalized list qualifier to be
// present locally. Do not infer identities from a shared surname.
fn lookup_anchor(question: &str) -> Option<String> {
    let words: Vec<_> = question
        .split_whitespace()
        .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
        .collect();
    if words
        .first()
        .is_some_and(|w| w.eq_ignore_ascii_case("list"))
        && let Some(qualifier) = words.iter().skip(1).find(|w| !matches!(**w, "all" | "the"))
        && title(qualifier)
    {
        return Some(qualifier.to_lowercase());
    }
    let mut pairs = words.get(1..)?.windows(2).filter_map(|pair| {
        let [a, b] = pair else { return None };
        (title(a) && title(b)).then(|| format!("{a} {b}").to_lowercase())
    });
    let name = pairs.next()?;
    pairs.next().is_none().then_some(name)
}

// A singular "who is the ..." lookup needs a role assignment. A name
// appearing elsewhere in a cited passage is insufficient. Collect explicit
// assignments once per batch so conflicting names also block publication.
struct Role {
    label: String,
    prefix: String,
    suffix: String,
    evidence: Vec<(super::PassageId, String, String)>,
}

impl Role {
    fn lookup(question: &str, sources: &AnswerSources<'_>) -> Option<Self> {
        let question = question.trim().trim_end_matches('?').to_lowercase();
        let (verb, subject) = ["is", "was"].into_iter().find_map(|verb| {
            question
                .strip_prefix(&format!("who {verb} the "))
                .map(|s| (verb, s))
        })?;
        let words: Vec<_> = subject.split_whitespace().collect();
        let role = match words.as_slice() {
            [role] | [role, "of" | "for" | "in", "this", _] => *role,
            _ => return None,
        };
        let mut lookup = Self {
            label: format!("{role}:"),
            prefix: format!("the {subject} {verb} "),
            suffix: format!(" {verb} the {subject}"),
            evidence: Vec::new(),
        };
        for passage in sources.passages {
            for line in passage.text.lines().map(str::trim) {
                if line.chars().take(301).count() > 300 {
                    continue;
                }
                let lower = line.trim_end_matches('.').to_lowercase();
                if let Some(name) = lookup.assigned_name(&lower) {
                    lookup
                        .evidence
                        .push((passage.passage_id, name.to_owned(), line.to_owned()));
                }
            }
        }
        Some(lookup)
    }

    fn assigned_name<'a>(&self, text: &'a str) -> Option<&'a str> {
        text.strip_prefix(&self.label)
            .or_else(|| text.strip_prefix(&self.prefix))
            .or_else(|| text.strip_suffix(&self.suffix))
            .map(str::trim)
    }

    fn verify(&self, text: &str, citations: &mut [super::CitationView]) -> bool {
        let lower = text.to_lowercase();
        let name = self.assigned_name(&lower).unwrap_or(&lower);
        if name.is_empty()
            || name
                .split_whitespace()
                .any(|w| matches!(w, "is" | "was" | "not" | "never" | "no" | "or" | "and"))
            || !name
                .chars()
                .all(|c| c.is_alphabetic() || " -'’".contains(c))
            || self.evidence.iter().any(|(_, other, _)| other != name)
        {
            return false;
        }
        !citations.is_empty()
            && citations.iter_mut().all(|citation| {
                let Some((_, _, quote)) = self
                    .evidence
                    .iter()
                    .find(|(id, _, _)| Some(*id) == citation.passage_id)
                else {
                    return false;
                };
                citation.quote.clone_from(quote);
                true
            })
    }
}

pub(super) struct Scope {
    role: Option<Role>,
    bound: Option<super::quantity::Bound>,
    open: bool,
    count: bool,
    anchor: Option<String>,
}

impl Scope {
    pub(super) fn new(question: &str, sources: &AnswerSources<'_>) -> Self {
        let open = open_question(question);
        Self {
            role: Role::lookup(question, sources),
            bound: super::quantity::percentage_bound(question),
            open,
            count: question
                .trim_start()
                .to_ascii_lowercase()
                .starts_with("how many "),
            anchor: (open || question.contains(" which "))
                .then(|| lookup_anchor(question))
                .flatten(),
        }
    }

    pub(super) fn accepts(&self, sources: &AnswerSources<'_>, claim: &mut ValidatedAnswer) -> bool {
        let Some(end) = trailing_citations(&claim.text) else {
            return self.role.is_none() && !self.count;
        };
        let Some(text) = claim.text.get(..end) else {
            return false;
        };
        let text = text
            .trim_start_matches("> ")
            .trim_matches(|c: char| c.is_whitespace() || "*-.`".contains(c));
        if (self.open && binary(text)) || (self.count && !super::has_number(text)) {
            return false;
        }
        if self
            .bound
            .as_ref()
            .is_some_and(|bound| !bound.matches(text))
        {
            return false;
        }
        if let Some(role) = &self.role
            && !role.verify(text, &mut claim.citations)
        {
            return false;
        }
        let Some(anchor) = &self.anchor else {
            return true;
        };
        let value = text.to_lowercase();
        if claim.text.starts_with("> ") {
            // The quotation has already been verified against the source.
            // Match inside that excerpt, including abbreviations and decimals.
            return contains_phrase(&value, anchor);
        }
        if text.len() > 2500 {
            return false;
        }
        let words: Vec<_> = text
            .split_whitespace()
            .map(|s| s.trim_matches(|c: char| !c.is_alphanumeric()))
            .collect();
        let names: Vec<_> = words
            .windows(2)
            .filter_map(|pair| {
                let [first, last] = pair else { return None };
                (title(first) && title(last) && *first != "The")
                    .then(|| format!("{first} {last}").to_lowercase())
            })
            .collect();
        // For short, copied answers require a local binding to the subject.
        // A different sentence in the same passage may describe another row.
        claim
            .citations
            .iter()
            .filter_map(|c| sources.resolve(&c.marker))
            .any(|p| {
                let lower = p.text.to_lowercase();
                let copied = contains_phrase(&lower, &value) || value.split_whitespace().all(title);
                lower.split(['.', '!', '?', '\n']).any(|line| {
                    contains_phrase(line, anchor)
                        && if copied {
                            contains_phrase(line, &value)
                        } else {
                            names.iter().all(|name| contains_phrase(line, name))
                        }
                })
            })
    }
}
