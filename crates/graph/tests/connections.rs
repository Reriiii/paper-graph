use domain::{
    dto::ConnectionEvidence,
    enums::{
        ConnectionKind, ConnectionOverrideAction, MetadataSource, PaperStatus, ReferenceSource,
    },
    ids::{PaperId, PassageId, TopicId},
    values::{ConnectionLabel, PublicationYear, TopicName},
};
use graph::connections::rebuild;
use serde::Deserialize;
use store::{
    authors::AuthorRepo,
    connections::ConnectionRepo,
    db::Db,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};

fn bibliography_entry(ordinal: u32, raw_text: &str) -> NewReference {
    NewReference {
        ordinal,
        raw_text: raw_text.into(),
        doi: None,
        arxiv_id: None,
        openalex_id: None,
        title_guess: None,
        first_author_guess: None,
        year_guess: None,
        source: ReferenceSource::Parsed,
    }
}

async fn ready_paper(
    db: &Db,
    topic: TopicId,
    title: &str,
    doi: &str,
    text: &str,
) -> Result<(PaperId, PassageId), Box<dyn std::error::Error>> {
    let papers = PaperRepo::new(db.clone());
    let passages = PassageRepo::new(db.clone());
    let mut new = NewPaper::new(title, PaperStatus::Processing, MetadataSource::Identifier);
    new.doi = Some(doi.parse()?);
    let paper = papers.insert(new).await?;
    TopicRepo::new(db.clone()).add_paper(topic, paper).await?;
    let ids = passages
        .replace_for_paper(
            paper,
            vec![NewPassage {
                ordinal: 0,
                page_start: 1,
                page_end: 1,
                char_start: 0,
                char_end: i64::try_from(text.chars().count())?,
                section: None,
                text: text.into(),
                is_reference: false,
            }],
        )
        .await?;
    let passage = *ids.first().ok_or("missing body passage")?;
    passages
        .set_embeddings(&[(passage, vec![0.1; 512])])
        .await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    Ok((paper, passage))
}

#[tokio::test]
async fn rebuild_keeps_manual_links_overrides_and_pinned_positions()
-> Result<(), Box<dyn std::error::Error>> {
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Synthesis")?, None).await?;
    let repo = ConnectionRepo::new(db.clone());
    let (a, _) = ready_paper(&db, topic, "Encoding", "10.1234/source", "We extend [1].").await?;
    let (b, _) = ready_paper(&db, topic, "Attention", "10.1234/target", "Prior work.").await?;
    let references = ReferenceRepo::new(db.clone());
    let shared = NewReference {
        doi: Some("10.1234/shared".parse()?),
        ..bibliography_entry(2, "[2] Shared work")
    };
    references
        .replace_for_paper(
            a,
            vec![
                NewReference {
                    doi: Some("10.1234/target".parse()?),
                    ..bibliography_entry(1, "[1] Attention")
                },
                shared.clone(),
            ],
        )
        .await?;
    references.replace_for_paper(b, vec![shared]).await?;
    assert!(repo.needs_refresh(topic).await?);
    rebuild(&db, topic, 5).await?;
    assert!(!repo.needs_refresh(topic).await?);
    assert_eq!(
        references.list_for_paper(a).await?[0].matched_paper_id,
        Some(b)
    );
    let view = repo.view(topic).await?;
    assert_eq!(view.edges.len(), 3);
    let suppressed_ids = view.edges.iter().map(|edge| edge.id).collect::<Vec<_>>();
    for e in view.edges {
        assert_eq!((e.from, e.to), (a, b));
        let action = if e.kind == ConnectionKind::Cites {
            assert!(e.directed);
            assert!(matches!(
                repo.detail(e.id).await?.1.evidence,
                ConnectionEvidence::Cites {
                    citing_sentence: Some(_),
                    citing_passage_id: Some(_),
                    ..
                }
            ));
            ConnectionOverrideAction::Removed
        } else {
            assert!(!e.directed);
            ConnectionOverrideAction::Hidden
        };
        repo.set_override(e.id, Some(action)).await?;
    }
    let manual = repo
        .add(
            topic,
            b,
            a,
            ConnectionLabel::new("extends")?,
            Some("my note".into()),
            true,
        )
        .await?;
    repo.pin(topic, a, Some((130., 200.))).await?;
    rebuild(&db, topic, 5).await?;
    let view = repo.view(topic).await?;
    assert_eq!(view.edges.len(), 1);
    assert_eq!(view.edges[0].id, manual);
    let pinned = view
        .nodes
        .iter()
        .find(|n| n.paper_id == a)
        .ok_or("missing node")?;
    assert!(pinned.pinned);
    assert_eq!((pinned.x, pinned.y), (130., 200.));
    assert_eq!(
        repo.suppressed(topic)
            .await?
            .into_iter()
            .map(|edge| edge.id)
            .collect::<Vec<_>>(),
        suppressed_ids
    );
    topics.remove_paper(topic, b).await?;
    assert!(repo.needs_refresh(topic).await?);
    rebuild(&db, topic, 5).await?;
    assert!(repo.view(topic).await?.edges.is_empty());
    topics.add_paper(topic, b).await?;
    rebuild(&db, topic, 5).await?;
    assert!(repo.view(topic).await?.edges.is_empty());
    Ok(())
}

#[derive(Deserialize)]
struct GraphExpectations {
    shared_work: Vec<ExpectedWork>,
}

#[derive(Deserialize)]
struct ExpectedWork {
    key: String,
    ordinals: [u32; 2],
}

#[tokio::test]
async fn rebuild_keeps_exact_shared_witnesses_and_prefers_a_located_citation()
-> Result<(), Box<dyn std::error::Error>> {
    let db = Db::open_in_memory()?;
    let topic = TopicRepo::new(db.clone())
        .create(TopicName::new("Exact bibliography entries")?, None)
        .await?;
    let (a, passage) = ready_paper(
        &db,
        topic,
        "Encoding",
        "10.1234/source",
        "We extend [2]. We also cite [3].",
    )
    .await?;
    let (b, _) = ready_paper(&db, topic, "Attention", "10.1234/target", "Prior work.").await?;
    let references = ReferenceRepo::new(db.clone());
    let fuzzy = NewReference {
        title_guess: Some("A common ambiguous title".into()),
        first_author_guess: Some("Kim".into()),
        year_guess: Some(2021),
        ..bibliography_entry(11, "[11] A common ambiguous title")
    };
    references
        .replace_for_paper(
            a,
            vec![
                NewReference {
                    doi: Some("DOI:10.1234/OUTSIDE".parse()?),
                    ..bibliography_entry(9, "[9] Later duplicate")
                },
                NewReference {
                    doi: Some("10.1234/target".parse()?),
                    ..bibliography_entry(1, "[1] Unlocated entry")
                },
                NewReference {
                    doi: Some("10.1234/target".parse()?),
                    ..bibliography_entry(2, "[2] First located entry")
                },
                NewReference {
                    doi: Some("10.1234/target".parse()?),
                    ..bibliography_entry(3, "[3] Later located entry")
                },
                NewReference {
                    doi: Some("10.1234/outside".parse()?),
                    arxiv_id: Some("2201.01234".parse()?),
                    ..bibliography_entry(4, "[4] Outside work")
                },
                NewReference {
                    arxiv_id: Some("2101.01234".parse()?),
                    ..bibliography_entry(6, "[6] Earlier preprint")
                },
                NewReference {
                    openalex_id: Some("W909".into()),
                    ..bibliography_entry(7, "[7] Identifiable provider work")
                },
                NewReference {
                    doi: Some("10.1234/conflicting".parse()?),
                    arxiv_id: Some("2301.01234".parse()?),
                    ..bibliography_entry(10, "[10] Conflicting work A")
                },
                fuzzy.clone(),
            ],
        )
        .await?;
    references
        .replace_for_paper(
            b,
            vec![
                NewReference {
                    openalex_id: Some("W555".into()),
                    source: ReferenceSource::Openalex,
                    ..bibliography_entry(3, "Outside work from metadata")
                },
                NewReference {
                    arxiv_id: Some("arXiv:2101.01234v3".parse()?),
                    ..bibliography_entry(5, "[5] Later preprint version")
                },
                NewReference {
                    openalex_id: Some("W909".into()),
                    ..bibliography_entry(7, "[7] Identifiable provider work")
                },
                NewReference {
                    openalex_id: Some("W555".into()),
                    arxiv_id: Some("https://arxiv.org/abs/2201.01234v4".parse()?),
                    ..bibliography_entry(8, "[8] Explicit aliases for the outside work")
                },
                NewReference {
                    doi: Some("10.1234/conflicting".parse()?),
                    arxiv_id: Some("2302.01234".parse()?),
                    ..bibliography_entry(10, "[10] Conflicting work B")
                },
                fuzzy,
            ],
        )
        .await?;
    let repo = ConnectionRepo::new(db.clone());
    repo.add(
        topic,
        b,
        a,
        ConnectionLabel::new("related")?,
        Some("My note".into()),
        true,
    )
    .await?;
    rebuild(&db, topic, 5).await?;
    let view = repo.view(topic).await?;
    assert_eq!(view.nodes.len(), 2);
    assert_eq!(view.edges.len(), 4);
    let direct = view
        .edges
        .iter()
        .find(|edge| edge.kind == ConnectionKind::Cites)
        .ok_or("no citation")?;
    assert_eq!((direct.from, direct.to), (a, b));
    let detail = repo.detail_scoped(direct.identity(topic)).await?;
    assert!(matches!(detail.evidence, ConnectionEvidence::Cites {
        citing_passage_id: Some(id), citing_sentence: Some(ref sentence), ..
    } if id == passage && sentence == "We extend [2]."));
    let reference = detail.reference.ok_or("no current bibliography entry")?;
    assert_eq!(reference.ordinal, 2);
    assert_eq!(reference.raw_text, "[2] First located entry");

    let shared = view
        .edges
        .iter()
        .find(|edge| edge.kind == ConnectionKind::SharedReferences)
        .ok_or("no shared references")?;
    assert_eq!((shared.from, shared.to, shared.directed), (a, b, false));
    assert_eq!(shared.shared_work_count, Some(3));
    let expected: GraphExpectations = toml::from_str(include_str!(
        "../../../fixtures/graph/transformers/expected.toml"
    ))?;
    let page = repo
        .shared_references(shared.identity(topic), 0, None)
        .await?;
    assert_eq!(page.work_count, 3);
    assert_eq!(page.next_offset, None);
    assert_eq!(page.matches.len(), expected.shared_work.len());
    for (work, expected) in page.matches.iter().zip(expected.shared_work) {
        assert_eq!(work.work_key, expected.key);
        let [first, second] = &work.entries;
        assert_eq!([first.ordinal, second.ordinal], expected.ordinals);
        if work.work_key == "doi:10.1234/outside" {
            assert_eq!(first.raw_text, "[4] Outside work");
            assert_eq!(second.raw_text, "Outside work from metadata");
            assert_eq!(second.source, ReferenceSource::Openalex);
        }
    }

    let mut expected_nodes = view.nodes.clone();
    for node in &mut expected_nodes {
        (node.x, node.y) = (0., 0.);
    }
    graph::layout::layout(&mut expected_nodes, &[(a, b)]);
    assert_eq!(
        view.nodes, expected_nodes,
        "parallel edges share one spring"
    );

    references.replace_for_paper(a, vec![]).await?;
    assert!(repo.needs_refresh(topic).await?);
    rebuild(&db, topic, 5).await?;
    assert!(!repo.needs_refresh(topic).await?);
    assert_eq!(
        repo.view(topic)
            .await?
            .edges
            .iter()
            .map(|edge| edge.kind)
            .collect::<Vec<_>>(),
        vec![ConnectionKind::Manual, ConnectionKind::Similar]
    );
    assert!(
        repo.shared_references(shared.identity(topic), 0, None)
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn citation_inspector_uses_the_connection_from_its_own_topic()
-> Result<(), Box<dyn std::error::Error>> {
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let first = topics.create(TopicName::new("First topic")?, None).await?;
    let second = topics.create(TopicName::new("Second topic")?, None).await?;
    let (citing, passage) = ready_paper(
        &db,
        first,
        "Follow-up",
        "10.1234/followup",
        "We extend [1].",
    )
    .await?;
    topics.add_paper(second, citing).await?;
    let papers = PaperRepo::new(db.clone());
    let authors = AuthorRepo::new(db.clone());
    let mut targets = Vec::new();
    for topic in [first, second] {
        let mut earlier = NewPaper::new(
            "Benchmarking model alignment",
            PaperStatus::MetadataOnly,
            MetadataSource::Pdf,
        );
        earlier.year = Some(PublicationYear::new(2021, 2026)?);
        let id = papers.insert(earlier).await?;
        authors.set_paper_authors(id, &["R. Kim".into()]).await?;
        topics.add_paper(topic, id).await?;
        targets.push((topic, id));
    }
    let references = ReferenceRepo::new(db.clone());
    references
        .replace_for_paper(
            citing,
            vec![NewReference {
                title_guess: Some("Benchmarking model alignment".into()),
                first_author_guess: Some("R. Kim".into()),
                year_guess: Some(2021),
                ..bibliography_entry(1, "[1] Benchmarking model alignment")
            }],
        )
        .await?;
    for (topic, _) in &targets {
        rebuild(&db, *topic, 5).await?;
    }
    let graph = ConnectionRepo::new(db.clone());
    for (topic, target) in targets {
        let view = graph.view(topic).await?;
        let edge = view
            .edges
            .iter()
            .find(|edge| edge.kind == ConnectionKind::Cites)
            .ok_or("missing topic citation")?;
        assert_eq!((edge.from, edge.to), (citing, target));
        let detail = graph.detail_scoped(edge.identity(topic)).await?;
        assert_eq!(
            detail
                .reference
                .ok_or("missing bibliography evidence")?
                .ordinal,
            1
        );
        assert!(matches!(detail.evidence, ConnectionEvidence::Cites {
            citing_passage_id: Some(id), ..
        } if id == passage));
    }
    Ok(())
}
