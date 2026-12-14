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
async fn ask_places_the_mobile_switcher_before_the_thread_and_desktop_history_after() -> TestResult
{
    let app = TestApp::builder().build()?;
    let (topic, _) = seed(&app).await?;
    let response = app.get(&format!("/topics/{topic}/ask")).await?;
    let html = response.text()?;
    let (_, switcher) = html
        .split_once("class=\"ask-switcher\"")
        .ok_or("missing mobile conversation switcher")?;
    let (switcher, _) = switcher
        .split_once("class=\"ask-thread\"")
        .ok_or("mobile switcher should precede the thread")?;
    assert!(switcher.contains("<summary>"));
    assert!(switcher.contains("New conversation"));
    let (conversation, history) = html
        .split_once("class=\"ask-history\"")
        .ok_or("missing conversation history")?;
    assert!(conversation.contains("<textarea"));
    assert!(conversation.contains("Ask question"));
    assert!(history.contains("New conversation"));
    Ok(())
}

#[tokio::test]
async fn ask_without_a_key_offers_drafting_keyword_search_and_setup() -> TestResult {
    let app = TestApp::builder().openai_key_configured(false).build()?;
    let (topic, _) = seed(&app).await?;
    let response = app.get(&format!("/topics/{topic}/ask")).await?;
    let page = response.text()?;
    let (_, composer) = page
        .split_once("<form class=\"ask-composer\"")
        .ok_or("missing Ask composer")?;
    let (composer, _) = composer.split_once("</form>").ok_or("missing form end")?;
    let (_, textarea) = composer.split_once("<textarea").ok_or("missing question")?;
    let (textarea, _) = textarea.split_once('>').ok_or("missing textarea tag end")?;
    assert!(!textarea.contains("disabled"));
    let (before_submit, _) = composer
        .split_once(">Ask question</button>")
        .ok_or("missing question submit button")?;
    let (_, submit) = before_submit
        .rsplit_once("<button")
        .ok_or("missing submit tag")?;
    assert!(submit.contains("disabled"));
    assert!(submit.contains("aria-describedby=\"ask-key-required\""));
    assert!(composer.contains("Add an OpenAI API key to send questions."));
    assert!(!page.contains("OpenAI key not configured"));

    let search_url = format!("/topics/{topic}/search?mode=keyword");
    assert!(composer.contains(&format!("href=\"{search_url}\"")));
    assert!(composer.contains("href=\"/settings#openai-setup\""));
    let search = app.get(&search_url).await?;
    assert!(
        search
            .text()?
            .contains("<option value=\"Keyword\" selected")
    );
    let settings = app.get("/settings").await?;
    let settings = settings.text()?;
    assert!(settings.contains("id=\"openai-setup\""));
    assert!(settings.contains("<code>OPENAI_API_KEY</code>"));
    Ok(())
}

#[tokio::test]
async fn ask_uses_and_meters_the_selected_model_for_one_question() -> TestResult {
    let app = TestApp::builder()
        .metered(true)
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Selected model [S1]"])
                .with_stream(["Default model [S1]"]),
        )
        .build()?;
    let (topic, _) = seed(&app).await?;

    let page = app.get(&format!("/topics/{topic}/ask")).await?;
    let html = page.text()?;
    assert!(!html.contains("ask-key-required"));
    for model in domain::settings::ASK_MODELS {
        assert!(html.contains(model.label), "missing {}", model.label);
    }

    let invalid = events(
        &app,
        json!({"topic_id": topic, "question": "solar", "model": "unknown"}),
    )
    .await?;
    assert!(matches!(
        invalid.as_slice(),
        [AnswerEvent::Failed {
            error: AppError::Validation { .. }
        }]
    ));
    assert!(app.stub_model.requests().is_empty());

    for model in [Some("gpt-6.3-astra"), None] {
        let stream = events(
            &app,
            json!({"topic_id": topic, "question": "solar", "model": model}),
        )
        .await?;
        assert!(matches!(
            stream.last(),
            Some(AnswerEvent::Completed {
                outcome: Outcome::Answered,
                ..
            })
        ));
    }
    let calls = app.stub_model.requests();
    let models: Vec<_> = calls
        .iter()
        .map(|call| call.request.context.model.as_str())
        .collect();
    assert_eq!(models, ["gpt-6.3-astra", "gpt-6-luna"]);
    Ok(())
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
    assert_eq!(saved["scope_mode"], "fixed");
    assert_eq!(saved["scope_paper_ids"], json!([paper]));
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
    assert_eq!(history["scope_mode"], "fixed");
    assert_eq!(history["scope_paper_ids"], json!([]));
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
async fn existing_chat_can_expand_its_source_selection() -> TestResult {
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Solar activity [S1]."])
                .with_stream(["More solar activity [S1]."]),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let first = events(
        &app,
        json!({"topic_id":topic, "question":"solar", "scope_paper_ids":[paper]}),
    )
    .await?;
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = first.first()
    else {
        return Err("Missing initial turn".into());
    };
    let id = json!({"conversation_id":conversation_id});
    let read = || app.post_json("/api/get_conversation", &id);
    let original: Value = read().await?.json()?;
    assert_eq!(original["scope_paper_ids"], json!([paper]));
    let update = async |ids: Value| {
        app.post_json(
            "/api/set_conversation_scope",
            &json!({"topic_id":topic,"conversation_id":conversation_id,"scope_paper_ids":ids}),
        )
        .await
    };
    let outsider = PaperRepo::new(app.state.db.clone())
        .insert(NewPaper::new(
            "Outside topic",
            PaperStatus::Processing,
            MetadataSource::Pdf,
        ))
        .await?;
    let refused = update(json!([paper, outsider])).await?;
    assert!(!refused.status.is_success());
    assert_eq!(read().await?.json::<Value>()?, original);

    assert!(update(json!([])).await?.status.is_success());
    let empty: Value = read().await?.json()?;
    assert_eq!(empty["scope_mode"], "fixed");
    assert_eq!(empty["scope_paper_ids"], json!([]));
    assert!(update(Value::Null).await?.status.is_success());
    let next = events(&app, json!({"topic_id":topic,"conversation_id":conversation_id,"question":"What else about solar activity?"})).await?;
    let Some(AnswerEvent::Sources { sources }) = next
        .iter()
        .find(|event| matches!(event, AnswerEvent::Sources { .. }))
    else {
        return Err("Missing expanded source results".into());
    };
    assert!(sources.iter().any(|source| source.paper_id == paper));
    assert!(
        sources
            .iter()
            .any(|source| source.paper_title == "Solar wind")
    );
    let saved: Value = read().await?.json()?;
    assert_eq!(saved["scope_mode"], "all_ready");
    assert_eq!(saved["messages"][1], original["messages"][1]);
    assert_eq!(
        saved["messages"][2]["content"],
        "What else about solar activity?"
    );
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
