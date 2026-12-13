//! Match a topic's bibliography and similarities and atomically publish its layout.
use crate::{evidence, layout, matching::Matcher, similarity};
use domain::{dto::ConnectionEvidence, ids::TopicId};
use store::{
    connections::ConnectionRepo,
    db::{Db, StoreError},
};

/// Refresh all automatic edges and positions in a topic, preserving overrides and manual edges.
///
/// # Errors
/// Returns a storage error if the topic is absent or an update fails.
pub async fn rebuild(db: &Db, topic: TopicId, top_k: usize) -> Result<(), StoreError> {
    ConnectionRepo::new(db.clone())
        .rebuild(topic, move |update| {
            let threshold = update.threshold()?;
            let papers = update.candidates()?;
            let matcher = Matcher::new(&papers);
            let mut vectors = Vec::with_capacity(papers.len());
            for paper in &papers {
                let references = update.references(paper.id)?;
                let passages = update.passages(paper.id)?;
                for r in &references {
                    let target = matcher.resolve(r);
                    if target.map(|(id, _)| id) != r.matched_paper_id
                        || target.is_some_and(|(_, m)| m != r.match_method)
                    {
                        update.record_match(r.id, target)?;
                    }
                    if let Some((id, _)) = target {
                        let (citing_passage_id, citing_sentence) =
                            evidence::locate(r, &references, &passages).unzip();
                        update.automatic(
                            paper.id,
                            id,
                            ConnectionEvidence::Cites {
                                reference_id: r.id,
                                citing_sentence,
                                citing_passage_id,
                            },
                        )?;
                    }
                }
                if let Some(vector) = similarity::paper_vector(&passages) {
                    vectors.push((paper.id, vector));
                }
            }
            for (a, b, score) in similarity::strongest(&vectors, threshold, top_k) {
                update.automatic(
                    a,
                    b,
                    ConnectionEvidence::Similar {
                        score,
                        description: None,
                        cited_passage_ids: vec![],
                    },
                )?;
            }
            let mut view = update.finish()?;
            let pairs = view
                .edges
                .iter()
                .map(|e| (e.from, e.to))
                .collect::<Vec<_>>();
            layout::layout(&mut view.nodes, &pairs);
            update.save_layout(&view.nodes)
        })
        .await
}
