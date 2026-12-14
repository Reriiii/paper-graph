//! Match a topic's bibliography and similarities and atomically publish its layout.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};

use crate::{evidence, layout, matching::Matcher, shared_references::SharedReferences, similarity};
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
            let mut shared_references = SharedReferences::default();
            for paper in &papers {
                let references = update.references(paper.id)?;
                let passages = update.passages(paper.id)?;
                let mut citations = BTreeMap::new();
                for r in &references {
                    let target = matcher.resolve(r);
                    if target.map(|(id, _)| id) != r.matched_paper_id
                        || target.is_some_and(|(_, m)| m != r.match_method)
                    {
                        update.record_match(r.id, target)?;
                    }
                    if let Some((id, _)) = target {
                        // References arrive in bibliography order. Keep the first one
                        // with a body citation, or the first entry when none is located.
                        match citations.entry(id) {
                            Entry::Vacant(entry) => {
                                entry.insert((r.id, evidence::locate(r, &references, &passages)));
                            }
                            Entry::Occupied(mut entry) if entry.get().1.is_none() => {
                                if let Some(located) = evidence::locate(r, &references, &passages) {
                                    entry.insert((r.id, Some(located)));
                                }
                            }
                            Entry::Occupied(_) => {}
                        }
                    }
                }
                for (target, (reference_id, location)) in citations {
                    let (citing_passage_id, citing_sentence) = location.unzip();
                    update.automatic(
                        paper.id,
                        target,
                        ConnectionEvidence::Cites {
                            reference_id,
                            citing_sentence,
                            citing_passage_id,
                        },
                    )?;
                }
                for reference in references {
                    shared_references.add(reference);
                }
                if let Some(vector) = similarity::paper_vector(&passages) {
                    vectors.push((paper.id, vector));
                }
            }
            let shared = shared_references.finish();
            update.replace_reference_works(&shared.witnesses)?;
            for ((a, b), work_count) in shared.counts {
                update.automatic(a, b, ConnectionEvidence::SharedReferences { work_count })?;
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
                .map(|e| (e.from.min(e.to), e.from.max(e.to)))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            layout::layout(&mut view.nodes, &pairs);
            update.save_layout(&view.nodes)
        })
        .await
}
