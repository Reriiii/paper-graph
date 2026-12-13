use domain::{
    dto::ConnectionEvidence,
    enums::{
        ConnectionKind, ConnectionOverrideAction, MetadataSource, PaperStatus, ReferenceSource,
    },
    values::{ConnectionLabel, TopicName},
};
use graph::connections::rebuild;
use store::{
    connections::ConnectionRepo,
    db::Db,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};

#[tokio::test]
async fn rebuild_keeps_manual_links_overrides_and_pinned_positions()
-> Result<(), Box<dyn std::error::Error>> {
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Synthesis")?, None).await?;
    let papers = PaperRepo::new(db.clone());
    let passages = PassageRepo::new(db.clone());
    let repo = ConnectionRepo::new(db.clone());
    let mut ids = vec![];
    for (title, doi) in [
        ("Encoding", "10.1234/source"),
        ("Attention", "10.1234/target"),
    ] {
        let mut new = NewPaper::new(title, PaperStatus::Processing, MetadataSource::Identifier);
        new.doi = Some(doi.parse()?);
        let id = papers.insert(new).await?;
        topics.add_paper(topic, id).await?;
        let p = passages
            .replace_for_paper(
                id,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: 18,
                    section: None,
                    text: "We extend [1].".into(),
                    is_reference: false,
                }],
            )
            .await?;
        passages.set_embeddings(&[(p[0], vec![0.1; 512])]).await?;
        papers.set_status(id, PaperStatus::Ready, None).await?;
        ids.push(id);
    }
    let (a, b) = (ids[0], ids[1]);
    let references = ReferenceRepo::new(db.clone());
    references
        .replace_for_paper(
            a,
            vec![NewReference {
                ordinal: 1,
                raw_text: "[1] Attention".into(),
                doi: Some("10.1234/target".parse()?),
                arxiv_id: None,
                openalex_id: None,
                title_guess: None,
                first_author_guess: None,
                year_guess: None,
                source: ReferenceSource::Parsed,
            }],
        )
        .await?;
    rebuild(&db, topic, 5).await?;
    assert_eq!(
        references.list_for_paper(a).await?[0].matched_paper_id,
        Some(b)
    );
    let view = repo.view(topic).await?;
    assert_eq!(view.edges.len(), 2);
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
    assert_eq!(repo.suppressed(topic).await?.len(), 2);
    topics.remove_paper(topic, b).await?;
    rebuild(&db, topic, 5).await?;
    assert!(repo.view(topic).await?.edges.is_empty());
    topics.add_paper(topic, b).await?;
    rebuild(&db, topic, 5).await?;
    assert!(repo.view(topic).await?.edges.is_empty());
    Ok(())
}
