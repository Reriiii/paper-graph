//! On-demand performance checks for a 200-paper notebook (SC-006).

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use domain::{
    ids::TopicId,
    search::{SearchFilter, SearchMode},
};
use llm::stub::HashEmbedder;
use rusqlite::params;
use search::{hybrid::RetrievalConfig, service::SearchService};
use store::{db::Db, embedding};

const PAPER_COUNT: i64 = 200;
const PASSAGES_PER_PAPER: i64 = 25;

#[tokio::test]
#[ignore = "performance check run by cargo xtask perf"]
async fn searches_two_hundred_papers_within_two_seconds() -> Result<(), Box<dyn std::error::Error>>
{
    let db = Db::open_in_memory()?;
    db.call(|conn| {
        let tx = conn.transaction()?;
        let timestamp = "2020-01-01T00:00:00Z";
        tx.execute("INSERT INTO topic (id,name,name_key,created_at,updated_at) VALUES (1,'Synthetic corpus','synthetic corpus',?1,?1)", [timestamp])?;
        {
            let mut paper = tx.prepare("INSERT INTO paper (id,title,status,metadata_source,created_at,updated_at)
                VALUES (?1,?2,'ready','user',?3,?3)")?;
            let mut membership = tx.prepare("INSERT INTO topic_paper VALUES (1,?1,?2)")?;
            let mut passage = tx.prepare("INSERT INTO passage (paper_id,ordinal,page_start,page_end,char_start,char_end,text,embedding,in_references)
                VALUES (?1,?2,?3,?3,?4,?5,?6,?7,0)")?;
            let text = "The experiments compare calibration error under repeated training and describe the robustness of each method. ".repeat(20);
            let weights = embedding::encode(&[0.5; embedding::EMBEDDING_DIMS])?;
            for id in 1..=PAPER_COUNT {
                paper.execute(params![id, format!("Synthetic paper {id}"), timestamp])?;
                membership.execute(params![id, timestamp])?;
                let mut start = 0_i64;
                for ordinal in 0..PASSAGES_PER_PAPER {
                    let text = format!("Experiment {id}, passage {ordinal}. {text}");
                    let end = start + text.chars().count() as i64;
                    passage.execute(params![id, ordinal, ordinal + 1, start, end, text, weights])?;
                    start = end + 2;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }).await?;

    let search = SearchService::new(db, RetrievalConfig::default(), Some(Arc::new(HashEmbedder)));
    for mode in [SearchMode::Keyword, SearchMode::Hybrid] {
        let start = Instant::now();
        let response = search
            .search(
                TopicId::new(1),
                "calibration error",
                mode,
                &SearchFilter::default(),
                50,
            )
            .await?;
        let elapsed = start.elapsed();
        println!(
            "{mode:?}: {PAPER_COUNT} papers, {} passages in {elapsed:?}",
            PAPER_COUNT * PASSAGES_PER_PAPER
        );
        assert_eq!(response.hits.len(), 50);
        assert!(!response.degraded);
        assert!(
            elapsed <= Duration::from_secs(2),
            "{mode:?} took {elapsed:?}"
        );
    }
    Ok(())
}
