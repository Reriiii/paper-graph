//! Persist bibliographies before matching. This also covers metadata-only imports.
use domain::{enums::ReferenceSource, ids::PaperId};
use extract::{pdf::ExtractedDocument, references::extract_references};
use scholar::ReferencedWork;
use store::{
    db::{Db, StoreError},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};

use crate::pipeline::StageError;

/// Persist OpenAlex IDs at lookup time so a restarted job can reuse the results.
pub(crate) async fn save_works(
    db: &Db,
    paper: PaperId,
    works: Vec<ReferencedWork>,
) -> Result<(), StoreError> {
    let entries: Vec<_> = works
        .into_iter()
        .filter_map(|work| Some((work.openalex_id?, work.doi, work.title)))
        .take(2000)
        .zip(1_u32..)
        .map(|((id, doi, title), ordinal)| NewReference {
            ordinal,
            raw_text: format!("OpenAlex work {id}"),
            openalex_id: Some(id),
            doi,
            title_guess: title,
            arxiv_id: None,
            first_author_guess: None,
            year_guess: None,
            source: ReferenceSource::Openalex,
        })
        .collect();
    if !entries.is_empty() {
        ReferenceRepo::new(db.clone())
            .replace_for_paper(paper, entries)
            .await?;
    }
    Ok(())
}

fn parse(doc: &ExtractedDocument) -> Vec<NewReference> {
    let mut used = std::collections::HashSet::new();
    extract_references(doc)
        .into_iter()
        .zip(1_u32..)
        .filter_map(|(entry, i)| {
            let ordinal = entry
                .raw_text
                .strip_prefix('[')
                .and_then(|s| s.split_once(']'))
                .and_then(|(n, _)| n.parse().ok())
                .unwrap_or(i);
            used.insert(ordinal).then_some(NewReference {
                ordinal,
                raw_text: entry.raw_text,
                openalex_id: None,
                doi: entry.doi,
                arxiv_id: entry.arxiv_id,
                title_guess: entry.title_guess,
                first_author_guess: entry.first_author_guess,
                year_guess: entry.year_guess,
                source: ReferenceSource::Parsed,
            })
        })
        .collect()
}

pub(crate) async fn references(
    db: &Db,
    paper: PaperId,
    doc: ExtractedDocument,
) -> Result<(), StageError> {
    let repo = ReferenceRepo::new(db.clone());
    if !repo
        .list_for_paper(paper)
        .await?
        .iter()
        .any(|r| r.source == ReferenceSource::Openalex)
    {
        let parsed = tokio::task::spawn_blocking(move || parse(&doc)).await?;
        repo.replace_for_paper(paper, parsed).await?;
    }
    Ok(())
}

/// Rematch references and lay out each topic that contains this paper.
///
/// # Errors
/// Returns a storage error on lookup or rebuild failure.
pub async fn refresh_paper(db: &Db, paper: PaperId, top_k: usize) -> Result<(), StoreError> {
    for topic in TopicRepo::new(db.clone()).topics_of(paper).await? {
        graph::connections::rebuild(db, topic.id, top_k).await?;
    }
    Ok(())
}
