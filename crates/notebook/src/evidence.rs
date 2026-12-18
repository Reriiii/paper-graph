use search::hybrid::RetrievedPassage;

/// Only reorder evidence already admitted to the prompt. The stable order
/// retains fusion and graph preferences where no stronger local match exists.
pub(crate) fn rerank(question: &str, hits: &mut [RetrievedPassage]) {
    if question.len() > 512 || hits.len() < 2 {
        return;
    }
    let query = question.to_ascii_lowercase();
    let numeric = query.contains("percent");
    let leadership = query
        .split_whitespace()
        .any(|w| matches!(w, "lead" | "leads" | "led" | "leader"))
        && ["who ", "which individual ", "which person "]
            .iter()
            .any(|p| query.starts_with(p));
    let mut terms: Vec<_> = words(&query)
        .filter(|w| {
            !matches!(
                *w,
                "a" | "an"
                    | "the"
                    | "or"
                    | "and"
                    | "as"
                    | "of"
                    | "to"
                    | "by"
                    | "for"
                    | "from"
                    | "this"
                    | "that"
                    | "in"
                    | "on"
                    | "at"
                    | "is"
                    | "are"
                    | "has"
                    | "was"
                    | "were"
                    | "do"
                    | "does"
                    | "did"
                    | "what"
                    | "which"
                    | "who"
                    | "how"
                    | "many"
                    | "much"
                    | "all"
                    | "according"
                    | "document"
                    | "report"
                    | "percentage"
                    | "percent"
                    | "list"
                    | "give"
                    | "please"
            )
        })
        .collect();
    terms.sort_unstable();
    terms.dedup();
    if terms.is_empty() || terms.len() > 12 {
        return;
    }
    let count = crate::prompt::AnswerSources::new(hits).passages.len();
    let Some(visible) = hits.get_mut(..count) else {
        return;
    };
    // Cross-paper source positions can encode comparison pairs even when
    // graph assistance is off and no comparison metadata is attached.
    if visible
        .windows(2)
        .any(|pair| matches!(pair, [a,b] if a.paper_id != b.paper_id))
    {
        return;
    }
    visible.sort_by_cached_key(|p| {
        let lower = p.text.to_ascii_lowercase();
        let score = lower
            .split(['\n', '!', '?'])
            .flat_map(|s| s.split(". "))
            .map(|line| {
                if leadership
                    && [
                        "lead coordinator ",
                        "program director ",
                        "project leader ",
                        " led by ",
                    ]
                    .iter()
                    .any(|label| line.contains(label))
                {
                    return 32;
                }
                if numeric && !line.contains('%') {
                    return 0;
                }
                let mut seen = 0u16;
                for term in words(line) {
                    if let Ok(index) = terms.binary_search(&term) {
                        seen |= 1 << index;
                    }
                }
                let matches = seen.count_ones();
                if matches < 2 && !(numeric && matches == 1 && terms.len() == 1) {
                    return 0;
                }
                matches * 2 + u32::from(p.page_start == p.page_end)
            })
            .max()
            .unwrap_or_default();
        std::cmp::Reverse(score)
    });
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::AnswerSources;
    use domain::ids::{PaperId, PassageId};

    #[test]
    fn grounding_rank_local_evidence() -> Result<(), Box<dyn std::error::Error>> {
        #[derive(serde::Deserialize)]
        struct Cases {
            case: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            question: String,
            first: Option<String>,
            #[serde(default)]
            must_refuse: bool,
        }
        let cases: Cases = toml::from_str(include_str!(
            "../../../fixtures/grounding/verified-evidence/cases.toml"
        ))?;
        let hits: Vec<_> =
            include_str!("../../../fixtures/grounding/verified-evidence/sources/report.md")
                .split("---")
                .zip(1_i64..)
                .map(|(text, id)| RetrievedPassage {
                    passage_id: PassageId::new(id),
                    paper_id: PaperId::new(1),
                    paper_title: "Report".into(),
                    year: None,
                    page_start: id,
                    page_end: id,
                    section: None,
                    text: text.trim().into(),
                    char_start: 0,
                    char_end: 200,
                    score: 1.0,
                    fts_rank: None,
                    vector_rank: None,
                    cosine: None,
                })
                .collect();
        for case in cases.case {
            let mut ranked = hits.clone();
            rerank(&case.question, &mut ranked);
            let sources = AnswerSources::new(&ranked);
            if case.must_refuse {
                assert_eq!(ranked, hits);
                assert!(sources.validate("NOT_FOUND")?.citations.is_empty());
            } else {
                let first = case.first.ok_or("missing anchor")?;
                let preview = sources.previews().into_iter().next().ok_or("no sources")?;
                assert!(preview.quote.contains(&first), "{}", case.question);
                let answer = sources.validate("Answer [S1]")?;
                assert_eq!(
                    answer.citations.first().and_then(|c| c.passage_id),
                    ranked.first().map(|p| p.passage_id)
                );
            }
        }
        Ok(())
    }
}
