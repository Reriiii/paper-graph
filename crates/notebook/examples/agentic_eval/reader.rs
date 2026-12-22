//! Only the annotated development arm opens this second view of the corpus.
use super::{BTreeMap, BTreeSet, Deserialize, RunError};
use notebook::agent::diagnostics::ReaderContext;
use std::{fs::File, io::BufReader, path::Path};

#[derive(Deserialize)]
struct Paper {
    qas: Vec<Question>,
}

#[derive(Deserialize)]
struct Question {
    question_id: String,
    answers: Vec<Annotation>,
}

#[derive(Deserialize)]
struct Annotation {
    answer: Evidence,
}

#[derive(Deserialize)]
struct Evidence {
    evidence: Vec<String>,
}

#[derive(Default)]
pub(super) struct References(BTreeMap<String, BTreeSet<String>>);

impl References {
    pub fn load(mode: &str, split: &str, corpus: &Path) -> Result<Self, RunError> {
        if mode.starts_with("route-reader-") && !matches!(split, "dev" | "train") {
            return Err("reader diagnostics are restricted to dev and train".into());
        }
        if mode != "route-reader-reference" {
            return Ok(Self::default());
        }
        let papers: BTreeMap<String, Paper> =
            serde_json::from_reader(BufReader::new(File::open(corpus)?))?;
        let mut refs = BTreeMap::new();
        for q in papers.into_values().flat_map(|p| p.qas) {
            let evidence = q
                .answers
                .into_iter()
                .flat_map(|a| a.answer.evidence)
                .collect();
            if refs.insert(q.question_id, evidence).is_some() {
                return Err("duplicate annotation ID".into());
            }
        }
        Ok(Self(refs))
    }

    pub fn context(
        &self,
        mode: &str,
        id: &str,
        index: &[(i64, i64, String)],
    ) -> Result<Option<ReaderContext>, &'static str> {
        let refs = match mode {
            "route-reader-retrieved" => return Ok(Some(ReaderContext::Retrieved)),
            "route-reader-keyword" => return Ok(Some(ReaderContext::Keyword)),
            "route-reader-full" => None,
            "route-reader-reference" => {
                let refs = self
                    .0
                    .get(id)
                    .filter(|s| !s.is_empty())
                    .ok_or("no_text_references")?;
                for text in refs {
                    if text.starts_with("FLOAT SELECTED:") {
                        return Err("visual_reference");
                    }
                    match index.iter().filter(|(_, _, p)| p == text).count() {
                        0 => return Err("unmatched_reference"),
                        1 => (),
                        _ => return Err("ambiguous_reference"),
                    }
                }
                Some(refs)
            }
            _ => return Ok(None),
        };
        let ranges = index
            .iter()
            .filter(|(_, _, p)| refs.is_none_or(|r| r.contains(p)))
            .map(|(start, end, _)| *start..*end)
            .collect();
        Ok(Some(ReaderContext::Paragraphs(ranges)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn references_cannot_inject_text_or_pick_a_duplicate() -> Result<(), RunError> {
        let refs = References(BTreeMap::from([("x".into(), BTreeSet::from(["B".into()]))]));
        let mode = "route-reader-reference";
        let mut index = vec![(0, 1, "A".into())];
        assert!(refs.context(mode, "x", &index).is_err());
        index.push((3, 4, "B".into()));
        assert!(
            matches!(refs.context(mode,"x",&index)?, Some(ReaderContext::Paragraphs(r)) if r.len() == 1 && r.first() == Some(&(3..4)))
        );
        index.push((6, 7, "B".into()));
        assert!(refs.context(mode, "x", &index).is_err());
        assert!(refs.context(mode, "missing", &index).is_err());
        assert!(References::load(mode, "test", Path::new("unused")).is_err());
        assert!(References::load("route-control", "dev", Path::new("unused")).is_ok());
        Ok(())
    }
}
