//! Offline structured analyses and durable note citations.
mod support;
use std::{error::Error, sync::Arc};

use domain::{
    dto::{AnswerEvent, Cell},
    enums::{MetadataSource, NoteKind, Outcome, PaperStatus, UsageOperation},
    ids::{PaperId, TopicId},
    settings::Settings,
    values::TopicName,
};
use llm::stub::{HashEmbedder, StubLanguageModel};
use notebook::ask::AskService;
use serde_json::json;
use store::{
    conversations::ConversationRepo,
    db::Db,
    notes::NoteRepo,
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
use tokio::sync::mpsc;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;
const SOURCE: &str = include_str!(
    "../../../fixtures/grounding/transformers/sources/bert-masked-language-modeling.md"
);
const SUMMARY: &str = "Problem: Recover tokens [S1].\n\nMethod: Bidirectional Transformer [S1].\n\nData: Text [S1].\n\nFindings: Context on both sides [S1].\n\nLimitations: Some inputs are corrupted [S1].";

async fn setup(model: Arc<StubLanguageModel>) -> TestResult<(AskService, TopicId, Vec<PaperId>)> {
    let db = Db::open_in_memory()?;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Encoders")?, None).await?;
    let papers = PaperRepo::new(db.clone());
    let mut ids = Vec::new();
    for (title, text) in [
        ("BERT", SOURCE),
        ("Second", "The method uses another encoder."),
        ("Third", "The method uses embeddings."),
    ] {
        let id = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, id).await?;
        PassageRepo::new(db.clone())
            .replace_for_paper(
                id,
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
        papers.set_status(id, PaperStatus::Ready, None).await?;
        ids.push(id);
    }
    Ok((
        AskService {
            db,
            settings: Arc::new(Settings::default()),
            model,
            embedder: Arc::new(HashEmbedder),
            key_configured: true,
            image_verifier: None,
        },
        topic,
        ids,
    ))
}

#[tokio::test]
async fn summary_has_five_cited_sections_and_note_outlives_conversation_and_paper() -> TestResult {
    let model = Arc::new(StubLanguageModel::new().with_stream([SUMMARY]).with_json(
        support::review([
            (1, "Recover tokens", "tokens"),
            (1, "Bidirectional Transformer", "bidirectional Transformer"),
            (1, "Text", "text"),
            (1, "Context on both sides", "words"),
            (1, "Some inputs are corrupted", "corrupted"),
        ]),
    ));
    let (service, topic, ids) = setup(model.clone()).await?;
    let (tx, mut rx) = mpsc::channel(16);
    service.summarize_paper(topic, ids[0], &tx).await?;
    drop(tx);
    let Some(AnswerEvent::Started {
        conversation_id,
        message_id,
    }) = rx.recv().await
    else {
        return Err("missing start event".into());
    };
    let mut final_event = None;
    while let Some(event) = rx.recv().await {
        final_event = Some(event)
    }
    let Some(AnswerEvent::Completed {
        outcome: Outcome::Answered,
        citations,
        flags,
    }) = final_event
    else {
        return Err("missing completion event".into());
    };
    assert!(flags.is_empty());
    assert_eq!(citations.len(), 5);
    assert!(citations.iter().all(
        |c| c.paper_id == Some(ids[0]) && c.quote.contains("bidirectional Transformer encoder")
    ));
    assert_eq!(
        model.requests()[0].request.context.operation,
        UsageOperation::Analysis
    );
    let repo = NoteRepo::new(service.db.clone());
    let id = repo
        .save(
            topic,
            NoteKind::Summary,
            "Annotated".into(),
            None,
            Some(message_id),
            None,
        )
        .await?;
    ConversationRepo::new(service.db.clone())
        .delete(conversation_id)
        .await?;
    let loaded = NoteRepo::new(service.db.clone()).get(id).await?;
    assert_eq!(loaded.content, SUMMARY);
    assert_eq!(loaded.citations, citations);
    assert_eq!(loaded.source_message_id, None);
    PaperRepo::new(service.db.clone()).delete(ids[0]).await?;
    let removed = repo.get(id).await?;
    assert!(
        removed
            .citations
            .iter()
            .all(|c| c.passage_id.is_none() && c.paper_id.is_none() && c.paper_title == "BERT")
    );
    Ok(())
}

#[tokio::test]
async fn review_can_reject_well_formed_sections_with_real_markers() -> TestResult {
    let draft = SUMMARY.replace("Bidirectional Transformer", "Weather sensors");
    let model = Arc::new(
        StubLanguageModel::new()
            .with_stream([draft])
            .with_json(json!({"supported":false,"claims":[]})),
    );
    let (service, topic, ids) = setup(model.clone()).await?;
    let (tx, mut rx) = mpsc::channel(16);
    service.summarize_paper(topic, ids[0], &tx).await?;
    drop(tx);
    let mut completed = false;
    while let Some(event) = rx.recv().await {
        match event {
            AnswerEvent::Delta { text } => assert!(!text.contains("Weather sensors")),
            AnswerEvent::Completed {
                outcome, citations, ..
            } => {
                assert_eq!(outcome, Outcome::NotFound);
                assert!(citations.is_empty());
                completed = true;
            }
            _ => {}
        }
    }
    assert!(completed);
    let calls = model.requests();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].request.context.operation, UsageOperation::Analysis);
    Ok(())
}

#[tokio::test]
async fn rejects_incomplete_and_ungrounded_sections() -> TestResult {
    for bad in [
        SUMMARY.replace("Findings:", "Other:"),
        SUMMARY.replace("Text [S1]", "Text [S99]"),
        SUMMARY.replace("Text [S1]", "Text [S1 ]"),
    ] {
        let (service, topic, ids) =
            setup(Arc::new(StubLanguageModel::new().with_stream([bad]))).await?;
        let (tx, mut rx) = mpsc::channel(16);
        assert!(service.summarize_paper(topic, ids[0], &tx).await.is_err());
        drop(tx);
        while let Some(event) = rx.recv().await {
            assert!(!matches!(event, AnswerEvent::Delta { .. }), "draft escaped");
        }
    }
    Ok(())
}

#[tokio::test]
async fn overview_streams_only_the_validated_text() -> TestResult {
    let draft = "Themes: Encoders [S1] [S98].\n\nGroups of papers: Models [S2].\n\nOpen questions: Future work [S1].";
    let model = StubLanguageModel::new()
        .with_stream(["Themes: ", &draft[8..]])
        .with_json(support::review([
            (1, "Encoders", "encoder"),
            (2, "Models", "method"),
            (1, "Future work", "encoder"),
        ]));
    let (service, topic, _) = setup(Arc::new(model)).await?;
    let (tx, mut rx) = mpsc::channel(16);
    service.topic_overview(topic, &tx).await?;
    drop(tx);
    let mut deltas = Vec::new();
    while let Some(event) = rx.recv().await {
        if let AnswerEvent::Delta { text } = event {
            deltas.push(text);
        }
    }
    assert_eq!(deltas, [draft.replace("[S98]", "")]);
    Ok(())
}

#[tokio::test]
async fn comparison_reports_the_paper_that_lost_body_passages() -> TestResult {
    let model = Arc::new(StubLanguageModel::new());
    let (service, topic, ids) = setup(model.clone()).await?;
    let paper = *ids.last().ok_or("missing comparison fixture paper")?;
    PassageRepo::new(service.db.clone())
        .replace_for_paper(paper, Vec::new())
        .await?;
    let error = service
        .compare_papers(topic, ids, vec!["Method".into()])
        .await
        .expect_err("comparison requires live body passages for every selected paper");
    assert!(error.to_string().contains(&paper.to_string()));
    assert!(model.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn comparison_rejects_unknown_and_cross_paper_citations_and_preserves_valid_ones()
-> TestResult {
    let model = Arc::new(StubLanguageModel::new().with_json(json!({"rows":[
    {"paper_id":1,"cells":{"Method":{"text":"BERT","sources":["S1","S99"]}}},
    {"paper_id":2,"cells":{"Method":{"text":"Unsupported","sources":["S99"]}}},
    {"paper_id":3,"cells":{"Method":{"text":"Borrowed","sources":["S1"]}}}
    ]})));
    let (service, topic, ids) = setup(model.clone()).await?;
    let table = service
        .compare_papers(topic, ids.clone(), vec!["Method".into()])
        .await?;
    assert!(table.dropped_uncited_cells);
    assert_eq!(table.rows.len(), 3);
    assert!(
        matches!(&table.cells[0][0],Cell::Cited{citations,..} if citations.len()==1&&citations[0].paper_id==Some(ids[0]))
    );
    assert_eq!(table.cells[1][0], Cell::NotReported);
    assert_eq!(table.cells[2][0], Cell::NotReported);
    let calls = model.requests();
    assert!(calls[0].schema.as_ref().is_some_and(|s| s.strict));
    let repo = NoteRepo::new(service.db.clone());
    let note = repo
        .save(
            topic,
            NoteKind::Comparison,
            "Methods".into(),
            None,
            None,
            Some(table.clone()),
        )
        .await?;
    assert_eq!(repo.get(note).await?.comparison, Some(table));
    PaperRepo::new(service.db.clone()).delete(ids[0]).await?;
    let removed = repo.get(note).await?.comparison.ok_or("missing table")?;
    assert!(
        matches!(&removed.cells[0][0],Cell::Cited{citations,..} if citations[0].passage_id.is_none()&&citations[0].paper_title=="BERT")
    );
    Ok(())
}

#[tokio::test]
async fn comparison_requires_the_whole_measurement_in_its_own_paper() -> TestResult {
    let model=Arc::new(StubLanguageModel::new().with_json(json!({"rows":[
        {"paper_id":1,"cells":{"Results":{"text":"The Cedar test reached 84% accuracy.","sources":["S1"]}}},
        {"paper_id":2,"cells":{"Results":{"text":"The Cedar test reached 84% accuracy.","sources":["S2"]}}},
        {"paper_id":3,"cells":{"Results":{"text":"84% accuracy.","sources":["S3"]}}}
    ]})));
    let (service, topic, ids) = setup(model).await?;
    for (id, text) in ids.iter().zip([
        "The Cedar test reached 84% accuracy.",
        "The Cedar test reached 60% accuracy.",
        "The Cedar test did not reach 84% accuracy.",
    ]) {
        PassageRepo::new(service.db.clone())
            .replace_for_paper(
                *id,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 1,
                    page_end: 1,
                    char_start: 0,
                    char_end: i64::try_from(text.len())?,
                    section: None,
                    text: text.into(),
                    is_reference: false,
                }],
            )
            .await?;
    }
    let table = service
        .compare_papers(topic, ids, vec!["Results".into()])
        .await?;
    let [first, second, third] = table.cells.as_slice() else {
        return Err("wrong row count".into());
    };
    assert!(
        matches!(first.as_slice(),[Cell::Cited{citations,..}] if citations.iter().any(|citation|citation.quote=="The Cedar test reached 84% accuracy."))
    );
    assert_eq!(second.as_slice(), [Cell::NotReported]);
    assert_eq!(third.as_slice(), [Cell::NotReported]);
    assert!(table.dropped_uncited_cells);
    Ok(())
}
