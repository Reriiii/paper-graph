//! On-demand layout checks at representative topic sizes (SC-004).

use std::time::{Duration, Instant};

use domain::{dto::GraphNode, enums::PaperStatus, ids::PaperId};
use graph::layout::layout;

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
