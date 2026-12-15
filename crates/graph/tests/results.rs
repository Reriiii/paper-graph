//! Offline scope, provenance, and comparison tests for labelled evidence.

use domain::{
    enums::{MessageRole, MetadataSource, Outcome, PaperStatus},
    evidence_graph::ResultRelation,
    ids::{PaperId, PassageId},
    values::TopicName,
};
use graph::results::assemble;
use store::{
    conversations::{ConversationRepo, NewCitation},
    db::Db,
    evidence_graph::topic_sources,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};

const FIXTURE: &str =
    include_str!("../../../fixtures/grounding/interactive-evidence-graph/sources/comparisons.md");
const CLAIM: &str = "Nesting increased the rate of structural mistakes.";

async fn add(
    db: &Db,
    title: &str,
    text: &str,
) -> Result<(PaperId, PassageId), Box<dyn std::error::Error>> {
    let papers = PaperRepo::new(db.clone());
    let paper = papers
        .insert(NewPaper::new(
            title,
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    let ids = PassageRepo::new(db.clone())
        .replace_for_paper(
            paper,
            vec![NewPassage {
                ordinal: 0,
                page_start: 3,
                page_end: 3,
                char_start: 0,
                char_end: i64::try_from(text.chars().count())?,
                section: None,
                text: text.into(),
                is_reference: false,
            }],
        )
        .await?;
    papers.set_status(paper, PaperStatus::Ready, None).await?;
    Ok((paper, *ids.first().ok_or("missing fixture passage")?))
}

#[tokio::test]
async fn grounded_relationships_keep_live_sources_in_the_active_topic()
-> Result<(), Box<dyn std::error::Error>> {
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Expressions")?, None).await?;
    let other = topics
        .create(TopicName::new("Private collection")?, None)
        .await?;
    let mut foreign = None;
    for entry in FIXTURE.trim().split("\n\n") {
        let (title, row) = entry.split_once('\n').ok_or("missing fixture row")?;
        let (paper, passage) = add(&db, title.trim_start_matches("## "), row).await?;
        if title.ends_with("Foreign collection") {
            foreign = Some(passage);
            topics.add_paper(other, paper).await?;
        } else {
            topics.add_paper(topic, paper).await?;
        }
    }
    let (paper, claim) = add(&db, "Qualitative study", CLAIM).await?;
    topics.add_paper(topic, paper).await?;
    let conversations = ConversationRepo::new(db.clone());
    let conversation = conversations
        .create(topic, vec![paper], "What failed?".into())
        .await?;
    let answer = conversations
        .append_message(
            conversation,
            MessageRole::Assistant,
            String::new(),
            None,
            vec![],
        )
        .await?;
    conversations
        .finish_answer(
            conversation,
            answer,
            "A cited finding [S1].".into(),
            Outcome::Answered,
            vec![],
            vec![NewCitation {
                marker: "S1".into(),
                passage_id: Some(claim),
                snapshot_paper_title: "Qualitative study".into(),
                snapshot_page: "3".into(),
                snapshot_quote: CLAIM.into(),
            }],
        )
        .await?;

    let (sources, limited) = topic_sources(&db, topic, None).await?;
    assert!(
        sources
            .iter()
            .any(|source| source.passage == claim && source.excerpt == CLAIM)
    );
    assert!(!sources.iter().any(|source| Some(source.passage) == foreign));
    let graph = assemble(sources, limited);
    assert_eq!(graph.results.len(), 5);
    for relation in [
        ResultRelation::SameValue,
        ResultRelation::DifferentValues,
        ResultRelation::DifferentConditions,
        ResultRelation::IncompleteContext,
    ] {
        assert!(
            graph
                .comparisons
                .iter()
                .any(|comparison| comparison.relation == relation)
        );
    }
    assert!(graph.comparisons.iter().any(|comparison| {
        comparison.relation == ResultRelation::SameValue
            && comparison.left.value != comparison.right.value
    }));
    let ranked = vec![
        (foreign.ok_or("missing foreign passage")?, "99%".into()),
        (claim, "…rate of structural mistakes.".into()),
    ];
    let (ranked_sources, _) = topic_sources(&db, topic, Some(ranked)).await?;
    assert_eq!(ranked_sources.len(), 1);
    assert_eq!(
        ranked_sources.first().map(|source| source.excerpt.as_str()),
        Some("rate of structural mistakes.")
    );
    assert_eq!(
        ranked_sources.first().map(|source| source.first_page),
        Some(3)
    );

    // Leave the old citation in history and replace the actual passage.
    PassageRepo::new(db.clone())
        .replace_for_paper(paper, vec![])
        .await?;
    let (sources, _) = topic_sources(&db, topic, None).await?;
    assert!(!sources.iter().any(|source| source.paper == paper));
    Ok(())
}
