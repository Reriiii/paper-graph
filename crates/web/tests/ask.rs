//! Stream and persistence contract with an offline model.
#![cfg(feature = "ssr")]
#[path = "ask/free.rs"]
mod free;
mod support;
use domain::{
    dto::AnswerEvent,
    enums::{AnswerFlag, MetadataSource, Outcome, PaperStatus},
    error::AppError,
    ids::{PaperId, TopicId},
    settings::ModelProvider,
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
async fn chat_index_requires_explicit_ready_sources_and_preserves_other_indexes() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let other = TopicRepo::new(app.state.db.clone())
        .create(TopicName::new("Other")?, None)
        .await?;
    let index = |topic, ids: Vec<PaperId>, prepare| {
        json!({
            "topic_id":topic, "paper_ids":ids, "embedding":"bge", "prepare":prepare
        })
    };
    for request in [
        index(other, vec![paper], true),
        index(topic, vec![], true),
        index(topic, vec![paper, paper], true),
    ] {
        assert!(
            !app.post_json("/api/chat_index", &request)
                .await?
                .status
                .is_success()
        );
    }
    for (passages, ranker, expected) in [
        (5, "off", "embedding"),
        (500, "off", "retrieval"),
        (10, "cohere", "reranker"),
    ] {
        let result = events(
            &app,
            json!({"topic_id":topic,"question":"Solar flare?", "scope_paper_ids":[paper],
            "retrieval":{"embedding":"bge","reranker":ranker,"passages":passages}}),
        )
        .await?;
        assert!(matches!(
            result.as_slice(),
            [AnswerEvent::Failed {
                error: AppError::Validation { field, .. }
            }] if field == expected
        ));
    }
    for (prepare, remaining) in [(false, 1), (true, 0), (true, 0)] {
        assert_eq!(
            app.post_json("/api/chat_index", &index(topic, vec![paper], prepare))
                .await?
                .json::<usize>()?,
            remaining
        );
    }
    let repo = PassageRepo::new(app.state.db.clone());
    assert_eq!(
        repo.missing_model_count(topic, &[], domain::settings::BGE_M3)
            .await?,
        1
    );
    assert_eq!(
        repo.missing_model_count(topic, &[paper], domain::settings::NVIDIA_EMBED)
            .await?,
        1
    );
    Ok(())
}

#[tokio::test]
async fn identical_review_is_reused_only_for_the_same_packet() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let answer = json!({"action":"answer","value":"Solar flare","ids":[1]});
    let approve = json!({"verdict":"publish","gap":""});
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(
            StubLanguageModel::new()
                .with_json(answer.clone())
                .with_json(approve.clone())
                .with_json(answer.clone())
                .with_json(answer)
                .with_json(approve),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    for (question, count) in [
        ("What does the solar flare paper discuss?", 2),
        ("What does the solar flare paper discuss?", 3),
        ("What does the solar flare paper describe?", 5),
    ] {
        let output=events(&app,json!({"topic_id":topic,"question":question,"scope_paper_ids":[paper],"retrieval":{"embedding":"keyword","reranker":"off","passages":5}})).await?;
        assert!(
            matches!(
                output.last(),
                Some(AnswerEvent::Completed {
                    outcome: Outcome::Answered,
                    ..
                })
            ),
            "{output:?}"
        );
        assert_eq!(app.stub_model.requests().len(), count);
    }
    Ok(())
}

#[tokio::test]
async fn all_sources_resolves_one_ready_caption_without_freezing_scope() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(StubLanguageModel::new())
        .build()?;
    let (_, paper) = seed_papers(&app, ["Other", "Figure 3: Solar flare activity."]).await?;
    let topics = TopicRepo::new(app.state.db.clone());
    let topic = topics.create(TopicName::new("Single")?, None).await?;
    topics.add_paper(topic, paper).await?;
    let output = events(
        &app,
        json!({"topic_id":topic,"question":"What is the caption of Figure 3?",
        "model":"auto","retrieval":{"embedding":"auto","reranker":"auto","passages":5}}),
    )
    .await?;
    assert!(app.stub_model.requests().is_empty(), "{output:?}");
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = output.first()
    else {
        return Err("no conversation".into());
    };
    let saved = store::conversations::ConversationRepo::new(app.state.db.clone())
        .get(*conversation_id)
        .await?;
    assert!(!saved.scope_is_fixed);
    assert!(saved.scope_paper_ids.is_empty());
    assert!(
        matches!(output.last(),Some(AnswerEvent::Completed{outcome:Outcome::Answered,citations,..})
        if citations.len()==1 && citations[0].paper_id==Some(paper))
    );
    Ok(())
}

#[tokio::test]
async fn auto_resolves_a_caption_before_testing_models() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(StubLanguageModel::new())
        .build()?;
    let (topic, paper) = seed_papers(&app, ["Other", "Figure 3: Solar flare activity."]).await?;
    let output=events(&app,json!({"topic_id":topic,"question":"What is the caption of Figure 3?",
        "scope_paper_ids":[paper],"model":"auto","retrieval":{"embedding":"auto","reranker":"auto","passages":5}})).await?;
    assert!(app.stub_model.requests().is_empty(), "{output:?}");
    assert!(
        matches!(output.last(),Some(AnswerEvent::Completed{outcome:Outcome::Answered,citations,..}) if citations.len()==1),
        "{output:?}"
    );
    Ok(())
}

#[tokio::test]
async fn auto_uses_first_healthy_reader_and_skips_unindexed_embeddings() -> TestResult {
    use domain::settings::{ChatModel, NVIDIA_CHAT, NVIDIA_SUPER};
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(
            StubLanguageModel::new()
                .with_error(llm::traits::ModelError::Timeout)
                .with_error(llm::traits::ModelError::Timeout)
                .with_json(json!({"ok":true}))
                .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
                .with_json(json!({"verdict":"publish","gap":""})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let output=events(&app,json!({"topic_id":topic,"question":"What does the solar flare paper discuss?",
        "scope_paper_ids":[paper],"model":"auto","retrieval":{"embedding":"auto","reranker":"auto","passages":5}})).await?;
    assert!(
        matches!(
            output.last(),
            Some(AnswerEvent::Completed {
                outcome: Outcome::Answered,
                ..
            })
        ),
        "{output:?}"
    );
    assert!(output.iter().any(|e|matches!(e,AnswerEvent::Progress{step} if step.stage==domain::dto::AnswerStage::CheckingModels)));
    assert!(output.iter().any(|e|matches!(e,AnswerEvent::Progress{step} if step.stage==domain::dto::AnswerStage::KeywordFallback)));
    let calls = app.stub_model.requests();
    let groq = ChatModel::Groq.id();
    assert_eq!(
        calls
            .iter()
            .map(|c| c.request.context.model.as_str())
            .collect::<Vec<_>>(),
        [NVIDIA_CHAT, NVIDIA_SUPER, groq, groq, groq]
    );
    Ok(())
}

#[tokio::test]
async fn auto_prefers_the_configured_ready_index_and_preserves_off() -> TestResult {
    check_auto_index(true).await
}

#[tokio::test]
async fn auto_uses_a_prepared_alternative_when_nvidia_is_missing() -> TestResult {
    check_auto_index(false).await
}

async fn check_auto_index(prefer_bge: bool) -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| {
            s.models.provider = ModelProvider::Nvidia;
            s.models.bge_cohere = prefer_bge;
        })
        .stub_model(
            StubLanguageModel::new()
                .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
                .with_json(json!({"verdict":"publish","gap":""})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let index = json!({"topic_id":topic,"paper_ids":[paper],"embedding":"bge","prepare":true});
    if prefer_bge {
        let other =
            json!({"topic_id":topic,"paper_ids":[paper],"embedding":"nvidia","prepare":true});
        assert_eq!(
            app.post_json("/api/chat_index", &other)
                .await?
                .json::<usize>()?,
            0
        );
    }
    assert_eq!(
        app.post_json("/api/chat_index", &index)
            .await?
            .json::<usize>()?,
        0
    );
    let output = events(
        &app,
        json!({"topic_id":topic,"question":"What does the solar flare paper discuss?",
        "scope_paper_ids":[paper],"retrieval":{"embedding":"auto","reranker":"off","passages":5}}),
    )
    .await?;
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = output.first()
    else {
        return Err(format!("{output:?}").into());
    };
    let saved = store::conversations::ConversationRepo::new(app.state.db.clone())
        .get(*conversation_id)
        .await?;
    let choice = saved
        .messages
        .last()
        .and_then(|m| m.activity.as_ref())
        .and_then(|a| a.retrieval);
    assert_eq!(
        choice.map(|c| c.embedding),
        Some(domain::settings::ChatEmbedding::Bge)
    );
    assert_eq!(
        choice.map(|c| c.reranker),
        Some(domain::settings::ChatReranker::Off)
    );
    Ok(())
}

#[tokio::test]
async fn real_rate_limit_supersedes_cached_health_for_next_auto_turn() -> TestResult {
    use domain::settings::{NVIDIA_CHAT, NVIDIA_SUPER};
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(
            StubLanguageModel::new()
                .with_json(json!({"ok":true}))
                .with_error(llm::traits::ModelError::RateLimited { retry_after: None })
                .with_json(json!({"ok":true}))
                .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
                .with_json(json!({"verdict":"publish","gap":""})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let request = json!({"topic_id": topic, "scope_paper_ids":[paper], "model":"auto",
        "question":"What does the solar flare paper discuss?",
        "retrieval":{"embedding":"auto","reranker":"auto","passages":5}});
    let first = events(&app, request.clone()).await?;
    assert!(matches!(first.last(), Some(AnswerEvent::Failed { .. })));
    let second = events(&app, request).await?;
    assert!(matches!(
        second.last(),
        Some(AnswerEvent::Completed {
            outcome: Outcome::Answered,
            ..
        })
    ));
    let calls = app.stub_model.requests();
    assert_eq!(
        calls
            .iter()
            .map(|r| r.request.context.model.as_str())
            .collect::<Vec<_>>(),
        [
            NVIDIA_CHAT,
            NVIDIA_CHAT,
            NVIDIA_SUPER,
            NVIDIA_SUPER,
            NVIDIA_SUPER
        ]
    );
    Ok(())
}

#[tokio::test]
async fn nvidia_local_image_verification_requires_an_explicit_nonconflicting_port() -> TestResult {
    let mut settings = domain::settings::Settings::default();
    settings.models.provider = ModelProvider::Nvidia;
    settings.models.local_vision_port = Some(settings.models.local_port);
    assert!(settings.validate().is_err());
    for enabled in [false, true] {
        let app = TestApp::builder()
            .settings(|s| {
                s.models.provider = ModelProvider::Nvidia;
                if enabled {
                    s.models.local_vision_port = std::num::NonZeroU16::new(8082);
                }
            })
            .build()?;
        assert_eq!(
            app.state.ask_service().await?.image_verifier.is_some(),
            enabled
        );
    }
    Ok(())
}

#[tokio::test]
async fn nvidia_reader_and_reviewer_are_scoped_to_one_turn() -> TestResult {
    use domain::settings::{NVIDIA_CHAT, NVIDIA_SUPER};
    let _router = CHAT_RENDER.read().await;
    let mut stub = StubLanguageModel::new();
    for _ in 0..2 {
        stub = stub
            .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
            .with_json(json!({"verdict":"publish","gap":""}));
    }
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(stub)
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let page = app.get(&format!("/topics/{topic}/ask")).await?;
    assert!(page.text()?.contains("Retrieval settings") && page.text()?.contains("Reader model"));
    assert!(!page.text()?.contains("Check models"));
    assert!(app.stub_model.requests().is_empty());
    let request = |model| {
        json!({"topic_id":topic,"question":"What does the solar flare paper discuss?",
        "scope_paper_ids":[paper],"model":model})
    };
    let bad = events(&app, request("unknown")).await?;
    assert!(matches!(
        bad.as_slice(),
        [AnswerEvent::Failed {
            error: AppError::Validation { .. }
        }]
    ));
    let mut custom = request(NVIDIA_SUPER);
    custom["retrieval"] =
        json!({"embedding":"nvidia","reranker":"off","passages":5,"reviewer":"ultra"});
    let first = events(&app, custom).await?;
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = first.first()
    else {
        return Err("missing conversation".into());
    };
    let next = events(
        &app,
        json!({"topic_id":topic,"conversation_id":conversation_id,
        "question":"What does the solar flare paper discuss?"}),
    )
    .await?;
    assert!(matches!(
        next.last(),
        Some(AnswerEvent::Completed {
            outcome: Outcome::Answered,
            ..
        })
    ));
    let calls = app.stub_model.requests();
    assert_eq!(
        calls
            .iter()
            .map(|c| c.request.context.model.as_str())
            .collect::<Vec<_>>(),
        [NVIDIA_SUPER, NVIDIA_CHAT, NVIDIA_CHAT, NVIDIA_CHAT]
    );
    assert_eq!(app.state.settings.models.answer(), NVIDIA_CHAT);
    let saved = app
        .post_json(
            "/api/get_conversation",
            &json!({"conversation_id":conversation_id}),
        )
        .await?
        .json::<domain::chat::ConversationView>()?;
    let logs = saved
        .messages
        .iter()
        .filter_map(|m| m.activity.as_ref())
        .collect::<Vec<_>>();
    assert_eq!(
        logs[0].retrieval.map(|c| c.reranker),
        Some(domain::settings::ChatReranker::Off)
    );
    assert_eq!(logs[1].retrieval, app.state.settings.chat_retrieval());
    assert_eq!(
        logs[0].retrieval.and_then(|c| c.reviewer),
        Some(domain::settings::ChatModel::Ultra)
    );
    assert_eq!(
        logs.iter().map(|a| a.model.as_str()).collect::<Vec<_>>(),
        [NVIDIA_SUPER, NVIDIA_CHAT]
    );
    for log in logs {
        use domain::dto::AnswerStage;
        assert_eq!(
            log.steps.iter().map(|s| s.stage).collect::<Vec<_>>(),
            [
                AnswerStage::Searching,
                AnswerStage::Matched(1),
                AnswerStage::Reading,
                AnswerStage::Reviewing
            ]
        );
        assert!(
            log.steps
                .windows(2)
                .all(|pair| pair[0].elapsed_ms <= pair[1].elapsed_ms)
        );
        assert!(log.steps.iter().all(|s| s.elapsed_ms <= log.elapsed_ms));
    }
    Ok(())
}

#[tokio::test]
async fn failed_reader_preserves_activity_without_review_or_private_data() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(StubLanguageModel::new().with_error(llm::traits::ModelError::Timeout))
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let stream = events(
        &app,
        json!({"topic_id":topic,"scope_paper_ids":[paper],
        "question":"What does the solar flare paper discuss?"}),
    )
    .await?;
    let Some(AnswerEvent::Started {
        conversation_id, ..
    }) = stream.first()
    else {
        return Err("missing conversation".into());
    };
    assert!(matches!(stream.last(), Some(AnswerEvent::Failed { .. })));
    let saved = app
        .post_json(
            "/api/get_conversation",
            &json!({"conversation_id":conversation_id}),
        )
        .await?
        .json::<domain::chat::ConversationView>()?;
    let answer = saved.messages.last().ok_or("missing failed turn")?;
    assert_eq!(answer.outcome, Some(Outcome::Error));
    let log = answer.activity.as_ref().ok_or("missing activity")?;
    assert_eq!(log.steps.len(), 3);
    assert_eq!(log.steps[2].stage, domain::dto::AnswerStage::Reading);
    assert!(!serde_json::to_string(log)?.to_lowercase().contains("solar"));
    assert!(answer.citations.is_empty());
    Ok(())
}

#[tokio::test]
async fn nvidia_chat_uses_ultra_for_both_roles_and_ignores_stale_model_picker() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(
            StubLanguageModel::new()
                .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
                .with_json(json!({"verdict":"publish","gap":""})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let answer=events(&app,json!({"topic_id":topic,"question":"What does the solar flare paper discuss?","model":"gpt-6.2-sol","scope_paper_ids":[paper]})).await?;
    use domain::dto::AnswerStage;
    assert!(matches!(
        answer.as_slice(),
        [
            AnswerEvent::Started { .. },
            AnswerEvent::Progress {
                step: domain::dto::AnswerStep {
                    stage: AnswerStage::Matched(1),
                    ..
                }
            },
            AnswerEvent::Progress {
                step: domain::dto::AnswerStep {
                    stage: AnswerStage::Reading,
                    ..
                }
            },
            AnswerEvent::Progress {
                step: domain::dto::AnswerStep {
                    stage: AnswerStage::Reviewing,
                    ..
                }
            },
            AnswerEvent::Delta { .. },
            AnswerEvent::Completed { .. },
        ]
    ));
    assert!(answer.iter().any(|event|matches!(event,AnswerEvent::Completed{outcome:Outcome::Answered,citations,..} if citations.len()==1)));
    let calls = app.stub_model.requests();
    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .all(|c| c.request.context.model == domain::settings::NVIDIA_CHAT)
    );
    Ok(())
}

#[tokio::test]
async fn cited_claim_requires_support_before_streaming_or_saving() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let source = "The hillside wind experiment used portable weather stations.";
    let question = "What instruments did the hillside wind experiment use?";
    for (draft, verdict, expected) in [
        (
            "The papers report soil moisture at sampling stations [S1].",
            json!({"supported":false,"claims":[]}),
            Outcome::NotFound,
        ),
        (
            "They did not use portable weather stations [S1].",
            support::review(&[("They did not use portable weather stations", source)]),
            Outcome::NotFound,
        ),
        (
            "They used portable weather stations [S1].\n\nThey used radar [S1].",
            support::review(&[("They used portable weather stations", source)]),
            Outcome::NotFound,
        ),
        (
            "They used portable weather stations and radar [S1].",
            support::review(&[("They used portable weather stations", source)]),
            Outcome::NotFound,
        ),
        (
            "The papers report soil moisture at sampling stations [S1].",
            support::review(&[(
                "The papers report soil moisture at sampling stations",
                "soil moisture",
            )]),
            Outcome::NotFound,
        ),
        (
            "They used portable weather stations [S1].",
            support::review(&[("They used portable weather stations", source)]),
            Outcome::Answered,
        ),
        (
            "Họ dùng trạm thời tiết di động [S1].",
            support::review(&[("Họ dùng trạm thời tiết di động", source)]),
            Outcome::Answered,
        ),
        (
            "They used radar [S1].",
            support::review(&[("They used radar", "Outside scope: radar")]),
            Outcome::NotFound,
        ),
        (
            "They used radar [S1].",
            support::review(&[("They used portable weather stations", source)]),
            Outcome::NotFound,
        ),
        (
            "They used radar [S1].",
            json!({"supported":true,"claims":[{"claim":"They used radar","quote":source,"marker":"S2","supported":true}]}),
            Outcome::NotFound,
        ),
        (
            "They used radar [S1].",
            json!({"supported":true,"claims":[{"claim":"They used radar","quote":source,"marker":"S1","supported":false}]}),
            Outcome::NotFound,
        ),
        (
            "An unreviewed claim [S1].",
            json!({"supported":"true","claims":[]}),
            Outcome::Error,
        ),
        ("A timed out claim [S1].", Value::Null, Outcome::Error),
    ] {
        let model = StubLanguageModel::new().with_stream([draft]);
        let app = TestApp::builder()
            .stub_model(if verdict.is_null() {
                model.with_error(llm::traits::ModelError::Timeout)
            } else {
                model.with_json(verdict)
            })
            .build()?;
        let (topic, paper) = seed_papers(&app, ["Outside scope: radar", source]).await?;
        let stream = events(
            &app,
            json!({"topic_id":topic,"question":question,"scope_paper_ids":[paper]}),
        )
        .await?;
        let Some(AnswerEvent::Started {
            conversation_id, ..
        }) = stream.first()
        else {
            return Err(format!("missing start: {stream:?}").into());
        };
        let saved = app
            .post_json(
                "/api/get_conversation",
                &json!({"conversation_id":conversation_id}),
            )
            .await?
            .json::<domain::chat::ConversationView>()?;
        let answer = saved.messages.last().ok_or("missing saved turn")?;
        assert_eq!(answer.outcome, Some(expected), "{draft}");
        let streamed: String = stream
            .iter()
            .filter_map(|event| match event {
                AnswerEvent::Delta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        if expected == Outcome::Answered {
            assert_eq!(answer.content, draft);
            assert_eq!(streamed, draft);
            assert!(
                matches!(answer.citations.as_slice(), [c] if c.paper_id == Some(paper) && c.quote == source)
            );
        } else {
            assert!(answer.citations.is_empty());
            assert!(!answer.content.contains("[S1]"));
            assert!(!streamed.contains("[S1]"));
            let claim = draft.split(" [S1]").next().ok_or("empty claim")?;
            assert!(!streamed.contains(claim) && !answer.content.contains(claim));
        }
        if expected == Outcome::Error {
            assert!(matches!(stream.last(), Some(AnswerEvent::Failed { .. })));
        } else {
            assert!(
                matches!(stream.last(), Some(AnswerEvent::Completed { outcome, citations, .. })
                if *outcome == expected && *citations == answer.citations)
            );
        }
        let calls = app.stub_model.requests();
        let [reader, review] = calls.as_slice() else {
            return Err("expected reader and reviewer".into());
        };
        assert_eq!(reader.request.context, review.request.context);
        let [InputMessage::User(data)] = review.request.input.as_slice() else {
            return Err("missing review data".into());
        };
        let data: Value = serde_json::from_str(data)?;
        assert_eq!(data["question"], question);
        assert_eq!(data["candidate"], draft);
        assert_eq!(data["evidence"], json!({"S1":source}));
        assert!(!review.request.instructions.contains(source));
    }
    Ok(())
}

#[tokio::test]
async fn local_chat_uses_qwen_without_a_key_and_keeps_openai_model_settings() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|settings| settings.models.provider = ModelProvider::LlamaCpp)
        .openai_key_configured(false)
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["The source discusses a solar flare [S1]."])
                .with_json(support::review(&[(
                    "The source discusses a solar flare",
                    "Solar flare",
                )])),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let answer = events(
        &app,
        json!({
            "topic_id": topic, "question": "What does the solar flare source discuss?",
            "model": "gpt-6.2-sol", "scope_paper_ids": [paper]
        }),
    )
    .await?;
    assert!(answer.iter().any(|event| matches!(event, AnswerEvent::Completed { outcome: Outcome::Answered, citations, .. } if citations.len() == 1)));
    let calls = app.stub_model.requests();
    let [call, review] = calls.as_slice() else {
        return Err("expected local generation and review".into());
    };
    assert_eq!(review.request.context, call.request.context);
    assert_eq!(call.request.context.model, "qwen2.5-7b-instruct-q4-k-m");
    assert_eq!(app.state.settings.models.answer_model, "gpt-6-luna");

    let refusal = events(
        &app,
        json!({
            "topic_id": topic, "question": "Quasicrystal stoichiometry?",
            "scope_paper_ids": [paper]
        }),
    )
    .await?;
    assert!(refusal.iter().any(|event| matches!(
        event,
        AnswerEvent::Completed {
            outcome: Outcome::NotFound,
            ..
        }
    )));
    assert_eq!(app.stub_model.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn graph_pair_requires_two_live_topic_sources_before_creating_a_turn() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["The studies discuss solar activity [S1]."])
                .with_json(support::review(&[(
                    "The studies discuss solar activity",
                    "Solar",
                )])),
        )
        .build()?;
    let (topic, second) = seed(&app).await?;
    let db = &app.state.db;
    let papers = PaperRepo::new(db.clone());
    let first = papers
        .list_in_topic(topic)
        .await?
        .into_iter()
        .find(|paper| paper.id != second)
        .ok_or("missing first fixture paper")?
        .id;
    let outside = papers
        .insert(NewPaper::new(
            "Other study",
            PaperStatus::MetadataOnly,
            MetadataSource::Pdf,
        ))
        .await?;
    let conversations = store::conversations::ConversationRepo::new(db.clone());
    let req = |pair, scope| json!({"topic_id":topic,"question":"solar","graph_pair":pair,"scope_paper_ids":scope});
    for args in [
        req([first, first], vec![first]),
        req([first, second], vec![second]),
        req([first, outside], vec![first, outside]),
    ] {
        let result = events(&app, args).await?;
        assert!(matches!(result.as_slice(), [AnswerEvent::Failed { .. }]));
        assert!(conversations.list(topic).await?.is_empty());
        assert!(app.stub_model.requests().is_empty());
    }

    let result = events(&app, req([first, second], vec![first, second])).await?;
    let id = result
        .into_iter()
        .find_map(|event| match event {
            AnswerEvent::Started {
                conversation_id, ..
            } => Some(conversation_id),
            _ => None,
        })
        .ok_or("missing graph pair conversation")?;
    assert_eq!(
        conversations.get(id).await?.scope_paper_ids,
        [first, second]
    );

    PassageRepo::new(db.clone())
        .replace_for_paper(second, Vec::new())
        .await?;
    let result = events(&app, req([first, second], vec![first, second])).await?;
    assert!(matches!(result.as_slice(), [AnswerEvent::Failed { .. }]));
    assert_eq!(conversations.list(topic).await?.len(), 1);
    assert_eq!(app.stub_model.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn graph_comparison_does_not_publish_unvalidated_citations() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(|settings| settings.graph.assisted_chat = true)
        .stub_model(StubLanguageModel::new().with_stream(["Invalid draft citation [S999]."]))
        .build()?;
    let (topic, second) = seed(&app).await?;
    let first = PaperRepo::new(app.state.db.clone())
        .list_in_topic(topic)
        .await?
        .into_iter()
        .find(|paper| paper.id != second)
        .ok_or("missing first source")?
        .id;
    let result = events(&app, json!({"topic_id":topic,"graph_pair":[first,second],"scope_paper_ids":[first,second],"question":"Compare the solar wind and solar flare studies."})).await?;
    assert!(result.iter().any(|event| matches!(event, AnswerEvent::Sources{sources} if !sources.is_empty() && sources.iter().all(|source|[first,second].contains(&source.paper_id)))));
    assert!(
        !result
            .iter()
            .any(|event| matches!(event, AnswerEvent::Delta{text} if text.contains("S999")))
    );
    assert!(
        matches!(result.last(),Some(AnswerEvent::Completed{outcome:Outcome::NotFound,citations,..}) if citations.is_empty())
    );
    Ok(())
}

// Leptos also renders during route discovery. Keep independent test routers
// out of page renders while allowing stream tests to run together and
// exercising concurrent requests on one server.
static CHAT_RENDER: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concurrent_chat_renders_complete_on_one_server() -> TestResult {
    let _render = CHAT_RENDER.write().await;
    let app = std::sync::Arc::new(TestApp::builder().build()?);
    let (topic, _) = seed(&app).await?;
    let mut requests = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let server = app.clone();
        requests.spawn(async move { server.get(&format!("/topics/{topic}/ask")).await });
    }
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while let Some(result) = requests.join_next().await {
            let response = result??;
            assert!(response.status.is_success());
            assert!(response.text()?.contains("<form class=\"ask-composer\""));
        }
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await?
}

#[tokio::test]
async fn chat_places_one_conversation_switcher_before_the_thread_and_composer() -> TestResult {
    let _render = CHAT_RENDER.write().await;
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
    assert!(switcher.contains("aria-label=\"Conversation history\""));
    let (header, _) = html
        .split_once("class=\"ask-thread\"")
        .ok_or("missing thread")?;
    assert!(header.contains("aria-label=\"New conversation\""));
    assert_eq!(html.matches("aria-label=\"New conversation\"").count(), 1);
    assert!(html.contains("<textarea"));
    assert!(html.contains("Send message"));
    Ok(())
}

#[tokio::test]
async fn ask_without_a_key_offers_drafting_keyword_search_and_setup() -> TestResult {
    let _render = CHAT_RENDER.write().await;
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
    let (before_submit, _) = page
        .split_once("Send message")
        .ok_or("missing question submit button")?;
    let (_, submit) = before_submit
        .rsplit_once("<button")
        .ok_or("missing submit tag")?;
    assert!(submit.contains("disabled"));
    assert!(submit.contains("aria-describedby=\"chat-send-reason\""));
    assert!(page.contains("Add an OpenAI API key to send messages."));
    assert!(!page.contains("OpenAI key not configured"));

    let search_url = format!("/topics/{topic}/search?mode=keyword");
    assert!(page.contains(&format!("href=\"{search_url}\"")));
    assert!(page.contains("href=\"/settings#openai-setup\""));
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
    let _render = CHAT_RENDER.write().await;
    let app = TestApp::builder()
        .metered(true)
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Selected model [S1]"])
                .with_json(support::review(&[("Selected model", "Solar")]))
                .with_stream(["Default model [S1]"])
                .with_json(support::review(&[("Default model", "Solar")])),
        )
        .build()?;
    let (topic, _) = seed(&app).await?;

    let page = app.get(&format!("/topics/{topic}/ask")).await?;
    let html = page.text()?;
    assert!(!html.contains("chat-send-reason"));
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
    assert_eq!(
        models,
        ["gpt-6.3-astra", "gpt-6.3-astra", "gpt-6-luna", "gpt-6-luna"]
    );
    Ok(())
}

#[tokio::test]
async fn scope_stream_validation_and_deleted_sources() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Result ", "[S1, S99]"])
                .with_json(support::review(&[("Result", "Solar")]))
                .with_stream(["Next [S1]"])
                .with_json(support::review(&[("Next", "Solar")])),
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
        AnswerEvent::Delta { text },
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
    assert_eq!(text, "Result [S1]");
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
    assert_eq!(
        saved["messages"][1]["activity"]["model"],
        app.state.settings.models.answer()
    );
    assert!(saved["messages"][0]["activity"].is_null());
    let next = events(
        &app,
        json!({"topic_id":topic,"question":"solar","conversation_id":conversation_id}),
    )
    .await?;
    assert!(matches!(next.get(1),Some(AnswerEvent::Sources{sources}) if sources.len()==1));
    assert!(format!("{:?}", app.stub_model.requests()[2].request.input).contains("Result [S1]"));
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
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["An attention architecture [S1]"])
                .with_json(support::review(&[(
                    "An attention architecture",
                    "attention architecture",
                )]))
                .with_stream(["Training uses parallel prediction [S1]"])
                .with_json(support::review(&[(
                    "Training uses parallel prediction",
                    "training uses parallel prediction",
                )])),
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
        matches!(requests.get(2).map(|r| r.request.input.as_slice()),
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
    assert_eq!(app.stub_model.requests().len(), 4);
    Ok(())
}

#[tokio::test]
async fn existing_chat_can_expand_its_source_selection() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_stream(["Solar activity [S1]."])
                .with_json(support::review(&[("Solar activity", "Solar")]))
                .with_stream(["More solar activity [S1]."])
                .with_json(support::review(&[("More solar activity", "Solar")])),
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
    let _router = CHAT_RENDER.read().await;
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
