//! Stream and persistence contract with an offline model.
#![cfg(feature = "ssr")]
mod support;
use domain::{
    dto::AnswerEvent,
    enums::{AnswerFlag, MetadataSource, Outcome, PaperStatus},
    error::AppError,
    ids::{PaperId, TopicId},
    values::TopicName,
};
use llm::{stub::StubLanguageModel, traits::InputMessage};
use serde_json::{Value, json};
use store::{
    papers::{NewPaper, PaperRepo},
    passages::{NewPassage, PassageRepo},
    topics::TopicRepo,
};
use support::{TestApp, TestResult};

async fn seed(app: &TestApp) -> TestResult<(TopicId, PaperId)> {
    seed_papers(app, ["Solar wind", "Solar flare"]).await
}

async fn seed_papers(app: &TestApp, papers_text: [&str; 2]) -> TestResult<(TopicId, PaperId)> {
    let db = &app.state.db;
    let topics = TopicRepo::new(db.clone());
    let topic = topics.create(TopicName::new("Space")?, None).await?;
    let papers = PaperRepo::new(db.clone());
    let mut ids = vec![];
    for title in papers_text {
        let paper = papers
            .insert(NewPaper::new(
                title,
                PaperStatus::Processing,
                MetadataSource::Pdf,
            ))
            .await?;
        topics.add_paper(topic, paper).await?;
        PassageRepo::new(db.clone())
            .replace_for_paper(
                paper,
                vec![NewPassage {
                    ordinal: 0,
                    page_start: 2,
                    page_end: 2,
                    char_start: 0,
                    char_end: title.len() as i64,
                    section: None,
                    text: title.into(),
                    is_reference: false,
                }],
            )
            .await?;
        papers.set_status(paper, PaperStatus::Ready, None).await?;
        ids.push(paper);
    }
    Ok((topic, ids[1]))
}
async fn events(app: &TestApp, request: Value) -> TestResult<Vec<AnswerEvent>> {
    let r = app.post_json("/api/ask", &request).await?;
    assert!(r.status.is_success(), "{}", r.text()?);
    Ok(r.text()?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?)
}

#[tokio::test]
async fn scope_stream_validation_and_deleted_sources() -> TestResult {
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Result ", "[S1, S99]"])
                .with_stream(["Next [S1]"]),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let stream = events(
        &app,
        json!({"topic_id":topic,"question":"solar","scope_paper_ids":[paper]}),
    )
    .await?;
    let [
        AnswerEvent::Started {
            conversation_id,
            message_id,
        },
        AnswerEvent::Sources { sources },
        AnswerEvent::Delta { .. },
        AnswerEvent::Delta { .. },
        AnswerEvent::Completed {
            outcome: Outcome::Answered,
            citations,
            flags,
        },
    ] = stream.as_slice()
    else {
        return Err(format!("{stream:?}").into());
    };
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].paper_id, paper);
    assert_eq!(flags, &[AnswerFlag::InvalidCitationsRemoved]);
    assert_eq!(citations[0].quote, "Solar flare");
    let id = json!({"conversation_id":conversation_id});
    let saved = app
        .post_json("/api/get_conversation", &id)
        .await?
        .json::<Value>()?;
    assert_eq!(saved["messages"][1]["id"], json!(message_id));
    assert_eq!(saved["messages"][1]["content"], "Result [S1]");
    let next = events(
        &app,
        json!({"topic_id":topic,"question":"solar","conversation_id":conversation_id}),
    )
    .await?;
    assert!(matches!(next.get(1),Some(AnswerEvent::Sources{sources}) if sources.len()==1));
    assert!(format!("{:?}", app.stub_model.requests()[1].request.input).contains("Result [S1]"));
    PaperRepo::new(app.state.db.clone()).delete(paper).await?;
    let history = app
        .post_json("/api/get_conversation", &id)
        .await?
        .json::<Value>()?;
    let citation = &history["messages"][1]["citations"][0];
    assert!(citation["passage_id"].is_null());
    assert_eq!(citation["paper_title"], "Solar flare");
    let removed = events(
        &app,
        json!({"topic_id":topic,"question":"solar","conversation_id":conversation_id}),
    )
    .await?;
    assert!(
        matches!(
            removed.last(),
            Some(AnswerEvent::Failed {
                error: AppError::Validation { .. }
            })
        ),
        "{removed:?}"
    );
    assert!(
        app.post_json("/api/delete_conversation", &id)
            .await?
            .status
            .is_success()
    );
    assert_eq!(
        app.post_json("/api/list_conversations", &json!({"topic_id":topic}))
            .await?
            .json::<Value>()?,
        json!([])
    );
    Ok(())
}

#[tokio::test]
async fn scoped_follow_up_retrieves_context_but_standalone_questions_do_not() -> TestResult {
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["An attention architecture [S1]"])
                .with_stream(["Training uses parallel prediction [S1]"]),
        )
        .build()?;
    let (topic, paper) = seed_papers(
        &app,
        [
            "Transformer attention outside the selection.",
            "Transformer attention architecture. Transformer training uses parallel prediction.",
        ],
    )
    .await?;
    let first = events(
        &app,
        json!({"topic_id":topic, "scope_paper_ids":[paper], "question":"How does Transformer attention work?"}),
    )
    .await?;
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = first.first()
    else {
        return Err(format!("{first:?}").into());
    };

    let follow_up = "And how is it trained?";
    let request = |question: &str| json!({"topic_id":topic, "conversation_id":conversation_id, "question":question});
    let next = events(&app, request(follow_up)).await?;
    let Some(AnswerEvent::Completed {
        outcome: Outcome::Answered,
        citations,
        ..
    }) = next.last()
    else {
        return Err(format!("{next:?}").into());
    };
    assert!(matches!(next.get(1), Some(AnswerEvent::Sources { sources }) if sources.len() == 1));
    assert!(
        matches!(citations.as_slice(), [citation] if citation.paper_id == Some(paper)
        && citation.quote.contains("training uses parallel prediction"))
    );
    let requests = app.stub_model.requests();
    assert!(
        matches!(requests.last().map(|r| r.request.input.as_slice()),
        Some([InputMessage::User(data)]) if data.ends_with("<question>And how is it trained?</question>"))
    );
    let saved = app
        .post_json(
            "/api/get_conversation",
            &json!({"conversation_id":conversation_id}),
        )
        .await?
        .json::<Value>()?;
    assert_eq!(saved["messages"][2]["content"], follow_up);

    let unrelated = events(&app, request("And what is the capital of France?")).await?;
    assert!(matches!(unrelated.last(), Some(AnswerEvent::Completed {
        outcome: Outcome::NotFound, citations, ..
    }) if citations.is_empty()));
    assert_eq!(app.stub_model.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn no_paid_calls_for_refusal_missing_key_or_exhausted_budget() -> TestResult {
    for key in [false, true] {
        let app = TestApp::builder()
            .openai_key_configured(key)
            .settings(|s| s.budget.monthly_limit_usd = 1.0)
            .build()?;
        let (topic, _) = seed(&app).await?;
        if key {
            let stream = events(&app, json!({"topic_id":topic,"question":"sourdough"})).await?;
            assert!(matches!(
                stream.last(),
                Some(AnswerEvent::Completed {
                    outcome: Outcome::NotFound,
                    ..
                })
            ));
            store::usage::UsageRepo::new(app.state.db.clone())
                .insert(store::usage::NewUsageRecord {
                    at: time::OffsetDateTime::now_utc(),
                    operation: domain::enums::UsageOperation::Answer,
                    topic_id: Some(topic),
                    model: "stub".into(),
                    input_tokens: 1,
                    output_tokens: 1,
                    estimated_cost_usd: 1.0,
                })
                .await?;
        }
        let stream = events(&app, json!({"topic_id":topic,"question":"solar"})).await?;
        assert!(
            matches!(
                (key, stream.last()),
                (
                    true,
                    Some(AnswerEvent::Failed {
                        error: AppError::BudgetExceeded { .. }
                    })
                ) | (
                    false,
                    Some(AnswerEvent::Failed {
                        error: AppError::ModelUnavailable { .. }
                    })
                )
            ),
            "{stream:?}"
        );
        assert!(app.stub_model.requests().is_empty());
    }
    Ok(())
}
