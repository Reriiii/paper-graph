use domain::{
    enums::{ReferenceMatchMethod as Method, ReferenceSource},
    ids::{PaperId, ReferenceId},
};
use graph::matching::Matcher;
use serde::Deserialize;
use std::collections::BTreeSet;
use store::{connections::Candidate, references::Reference};

#[derive(Deserialize)]
struct Fixture {
    paper: Vec<Entry>,
    reference: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    from: Option<i64>,
    title: Option<String>,
    author: Option<String>,
    year: Option<i32>,
    doi: Option<String>,
    arxiv: Option<String>,
    openalex: Option<String>,
}
#[derive(Deserialize)]
struct Expected {
    pairs: BTreeSet<[i64; 2]>,
}

#[test]
fn transformers_identifier_and_title_matches_meet_sc009() -> Result<(), Box<dyn std::error::Error>>
{
    let data: Fixture = toml::from_str(include_str!(
        "../../../fixtures/graph/transformers/papers/works.toml"
    ))?;
    let expected: Expected = toml::from_str(include_str!(
        "../../../fixtures/graph/transformers/expected.toml"
    ))?;
    let candidates = data
        .paper
        .into_iter()
        .zip(1..)
        .map(|(e, id)| Candidate {
            id: PaperId::new(id),
            title: e.title.unwrap_or_default(),
            first_author: e.author,
            year: e.year,
            doi: e.doi,
            arxiv_id: e.arxiv,
            openalex_id: e.openalex,
        })
        .collect::<Vec<_>>();
    let matcher = Matcher::new(&candidates);
    let mut found = BTreeSet::new();
    for (e, id) in data.reference.into_iter().zip(1..) {
        let from = e.from.ok_or("missing citing work")?;
        let reference = Reference {
            id: ReferenceId::new(id),
            citing_paper_id: PaperId::new(from),
            ordinal: 1,
            raw_text: "fixture".into(),
            parsed_title: e.title,
            parsed_first_author: e.author,
            parsed_year: e.year,
            doi: e.doi.as_deref().map(str::parse).transpose()?,
            arxiv_id: e.arxiv.as_deref().map(str::parse).transpose()?,
            openalex_id: e.openalex,
            matched_paper_id: None,
            match_method: Method::None,
            source: ReferenceSource::Parsed,
        };
        let result = matcher.resolve(&reference);
        match id {
            1 | 8 => assert_eq!(result, Some((PaperId::new(1), Method::Doi))),
            2 => assert_eq!(result, Some((PaperId::new(2), Method::Arxiv))),
            3 => assert_eq!(result, Some((PaperId::new(1), Method::Title))),
            4 => assert_eq!(result, Some((PaperId::new(3), Method::Openalex))),
            11.. => assert_eq!(result, None, "negative case {id}"),
            _ => {}
        }
        if let Some((to, _)) = result {
            found.insert([from, to.get()]);
        }
    }
    let correct = found.intersection(&expected.pairs).count();
    assert!(
        correct * 100 >= 90 * expected.pairs.len(),
        "recall: {correct}/{}",
        expected.pairs.len()
    );
    assert!(
        correct * 100 >= 95 * found.len(),
        "precision: {correct}/{}",
        found.len()
    );
    Ok(())
}
