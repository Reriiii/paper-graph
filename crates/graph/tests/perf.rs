//! On-demand layout and evidence checks at representative topic sizes.

use std::time::{Duration, Instant};

use domain::{
    dto::GraphNode,
    enums::{ConnectionKind, MetadataSource, PaperStatus, ReferenceSource},
    ids::PaperId,
    values::TopicName,
};
use graph::{connections::rebuild, layout::layout};
use store::{
    connections::ConnectionRepo,
    db::Db,
    papers::{NewPaper, PaperRepo},
    references::{NewReference, ReferenceRepo},
    topics::TopicRepo,
};

#[test]
#[ignore = "performance check run by cargo xtask perf"]
fn times_layout_for_one_hundred_and_five_hundred_papers() {
    for count in [100_i64, 500] {
        let mut nodes: Vec<_> = (0..count)
            .map(|index| GraphNode {
                paper_id: PaperId::new(index + 1),
                title: format!("Paper {}", index + 1),
                year: None,
                degree: 4,
                x: 0.0,
                y: 0.0,
                pinned: false,
                status: PaperStatus::Ready,
            })
            .collect();
        let links: Vec<_> = (0..count)
            .flat_map(|index| {
                [1, 13].map(|distance| {
                    (
                        PaperId::new(index + 1),
                        PaperId::new((index + distance) % count + 1),
                    )
                })
            })
            .collect();
        let start = Instant::now();
        layout(&mut nodes, &links);
        let elapsed = start.elapsed();
        println!(
            "Layout: {count} nodes, {} links in {elapsed:?}",
            links.len()
        );
        assert!(nodes.iter().all(|node| node.x.is_finite()
            && node.y.is_finite()
            && (node.x != 0. || node.y != 0.)));
        if count == 100 {
            assert!(
                elapsed <= Duration::from_secs(3),
                "100-node layout took {elapsed:?}"
            );
        }
    }
}

#[tokio::test]
#[ignore = "performance check for dense topic evidence"]
async fn times_dense_topic_rebuild_and_shared_reference_page()
-> Result<(), Box<dyn std::error::Error>> {
    const PAPER_COUNT: usize = 100;
    const WORK_COUNT: u32 = 32;
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics
        .create(TopicName::new("Dense evidence")?, None)
        .await?;
    let paper_repo = PaperRepo::new(db.clone());
    let reference_repo = ReferenceRepo::new(db.clone());
    let graph = ConnectionRepo::new(db.clone());

    for index in 0..PAPER_COUNT {
        let mut paper = NewPaper::new(
            format!("Test paper {index}"),
            PaperStatus::MetadataOnly,
            MetadataSource::Identifier,
        );
        paper.doi = Some(format!("10.1234/paper-{index}").parse()?);
        let id = paper_repo.insert(paper).await?;
        topics.add_paper(topic, id).await?;
        let mut entries = (1..=WORK_COUNT)
            .map(|ordinal| NewReference {
                ordinal,
                raw_text: format!("Shared bibliography work {ordinal}"),
                openalex_id: Some(format!("W{ordinal}")),
                doi: None,
                arxiv_id: None,
                title_guess: None,
                first_author_guess: None,
                year_guess: None,
                source: ReferenceSource::Openalex,
            })
            .collect::<Vec<_>>();
        if let Some(previous) = index.checked_sub(1) {
            entries.push(NewReference {
                ordinal: WORK_COUNT + 1,
                raw_text: format!("Cites test paper {previous}"),
                openalex_id: None,
                doi: Some(format!("10.1234/paper-{previous}").parse()?),
                arxiv_id: None,
                title_guess: None,
                first_author_guess: None,
                year_guess: None,
                source: ReferenceSource::Parsed,
            });
        }
        reference_repo.replace_for_paper(id, entries).await?;
    }

    let start = Instant::now();
    rebuild(&db, topic, 5).await?;
    let view = graph.view(topic).await?;
    let rebuild_time = start.elapsed();
    let shared = view
        .edges
        .iter()
        .find(|edge| edge.kind == ConnectionKind::SharedReferences)
        .ok_or("missing shared-reference edge")?;
    let start = Instant::now();
    let page = graph
        .shared_references(shared.identity(topic), 0, None)
        .await?;
    let page_time = start.elapsed();
    println!(
        "Dense topic: {} papers and {} edges in {rebuild_time:?}; first {} of {} shared references in {page_time:?}",
        view.nodes.len(),
        view.edges.len(),
        page.matches.len(),
        page.work_count
    );
    assert_eq!(view.nodes.len(), PAPER_COUNT);
    assert_eq!(
        view.edges.len(),
        PAPER_COUNT * (PAPER_COUNT - 1) / 2 + PAPER_COUNT - 1
    );
    assert_eq!(shared.shared_work_count, Some(WORK_COUNT));
    assert_eq!(page.work_count, WORK_COUNT);
    assert_eq!(page.matches.len(), 20);
    assert_eq!(page.next_offset, Some(20));
    assert!(
        rebuild_time <= Duration::from_secs(3),
        "100-paper graph took {rebuild_time:?}"
    );
    Ok(())
}
