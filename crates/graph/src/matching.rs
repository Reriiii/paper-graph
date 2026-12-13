//! Exact identifiers take precedence over conservative bibliographic matches.
use std::collections::{HashMap, HashSet};

use domain::{enums::ReferenceMatchMethod as Method, ids::PaperId};
use store::{authors::normalize_name, connections::Candidate, references::Reference};

pub(crate) fn surname(name: &str) -> Option<String> {
    let name = name.split_once(',').map_or(name, |(family, _)| family);
    let name = name
        .split_whitespace()
        .next_back()?
        .trim_matches(|ch: char| !ch.is_alphanumeric());
    (!name.is_empty()).then(|| normalize_name(name))
}

fn tokens(title: &str) -> HashSet<String> {
    title
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect()
}

struct Title {
    words: HashSet<String>,
    year: i32,
    id: PaperId,
}

/// Index each topic once, including duplicate identifiers as ambiguous matches.
#[derive(Default)]
pub struct Matcher<'a> {
    ids: HashMap<(Method, &'a str), Option<PaperId>>,
    authors: HashMap<String, Vec<Title>>,
}

impl<'a> Matcher<'a> {
    /// Build the identifier and surname indexes.
    pub fn new(papers: &'a [Candidate]) -> Self {
        let mut index = Self::default();
        for paper in papers {
            for (method, key) in [
                (Method::Doi, &paper.doi),
                (Method::Arxiv, &paper.arxiv_id),
                (Method::Openalex, &paper.openalex_id),
            ] {
                if let Some(key) = key {
                    index
                        .ids
                        .entry((method, key))
                        .and_modify(|v| *v = None)
                        .or_insert(Some(paper.id));
                }
            }
            if let (Some(year), Some(author)) =
                (paper.year, paper.first_author.as_deref().and_then(surname))
            {
                index.authors.entry(author).or_default().push(Title {
                    words: tokens(&paper.title),
                    year,
                    id: paper.id,
                });
            }
        }
        index
    }

    /// Return a single distinct non-self match, declining conflicting identifiers.
    pub fn resolve(&self, r: &Reference) -> Option<(PaperId, Method)> {
        let mut exact = None;
        for (method, key) in [
            (Method::Doi, r.doi.as_ref().map(|v| v.as_str())),
            (Method::Arxiv, r.arxiv_id.as_ref().map(|v| v.as_str())),
            (Method::Openalex, r.openalex_id.as_deref()),
        ] {
            if let Some(key) = key
                && let Some(id) = self.ids.get(&(method, key))
            {
                let id = (*id)?;
                if id == r.citing_paper_id || exact.is_some_and(|(other, _)| id != other) {
                    return None;
                }
                exact.get_or_insert((id, method));
            }
        }
        if exact.is_some() {
            return exact;
        }
        let author = surname(r.parsed_first_author.as_deref()?)?;
        let year = r.parsed_year?;
        let words = tokens(r.parsed_title.as_deref()?);
        if words.is_empty() {
            return None;
        }
        let mut matches = self.authors.get(&author)?.iter().filter(|p| {
            if p.year.abs_diff(year) > 1 || p.id == r.citing_paper_id {
                return false;
            }
            let common = words.intersection(&p.words).count();
            let union = words.len() + p.words.len() - common;
            common as f64 / union as f64 >= 0.85
        });
        let id = matches.next()?.id;
        matches.next().is_none().then_some((id, Method::Title))
    }
}
