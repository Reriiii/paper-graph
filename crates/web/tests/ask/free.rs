use super::*;
use domain::settings::{ChatModel, NVIDIA_SUPER};

#[path = "free/live.rs"]
mod live;

fn free_settings(s: &mut domain::settings::Settings) {
    s.models.provider = ModelProvider::Nvidia;
    s.models.free_only = true;
}

fn request(topic: TopicId, paper: PaperId, reviewer: ChatModel, question: &str) -> Value {
    json!({"topic_id":topic,"question":question,"scope_paper_ids":[paper],"model":NVIDIA_SUPER,
        "retrieval":{"embedding":"keyword","reranker":"off","passages":5,"reviewer":reviewer}})
}

#[tokio::test]
async fn free_auto_keeps_unindexed_retrieval_on_device() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(free_settings)
        .stub_model(
            StubLanguageModel::new()
                .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
                .with_json(json!({"verdict":"publish","gap":""})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let out=events(&app,json!({"topic_id":topic,"question":"What does the solar flare paper discuss?",
        "scope_paper_ids":[paper],"model":NVIDIA_SUPER,"retrieval":{"embedding":"auto","reranker":"auto","passages":5}})).await?;
    assert!(out.iter().any(|e|matches!(e,AnswerEvent::Progress{step} if step.stage==domain::dto::AnswerStage::SparseFallback)),"{out:?}");
    assert!(
        matches!(out.last(),Some(AnswerEvent::Completed{outcome:Outcome::Answered,citations,..}) if citations.len()==1 && citations[0].paper_id==Some(paper))
    );
    assert_eq!(app.stub_model.requests().len(), 2);
    Ok(())
}

#[tokio::test]
async fn free_only_blocks_stale_routes_and_keeps_auto_on_nvidia() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(free_settings)
        .stub_model(
            StubLanguageModel::new()
                .with_error(llm::traits::ModelError::Timeout)
                .with_error(llm::traits::ModelError::Timeout)
                .with_json(json!({"ok":true})),
        )
        .build()?;
    let (topic, paper) = seed(&app).await?;
    let mut q = request(
        topic,
        paper,
        ChatModel::OpenRouter,
        "What does the solar flare paper discuss?",
    );
    for role in ["reviewer", "model", "embedding", "reranker", "synthesis"] {
        let mut bad = q.clone();
        bad["retrieval"]["reviewer"] = json!(ChatModel::Super);
        if role == "model" {
            bad["model"] = json!(ChatModel::OpenRouter.id());
        } else {
            bad["retrieval"][role] = json!(if matches!(role, "embedding" | "reranker") {
                "bge"
            } else {
                "open_router"
            });
        }
        assert!(matches!(
            events(&app, bad).await?.as_slice(),
            [AnswerEvent::Failed {
                error: AppError::Validation { .. }
            }]
        ));
    }
    let check = app
        .post_json(
            "/api/check_chat_model",
            &json!({"id":ChatModel::OpenRouter.id()}),
        )
        .await?;
    assert!(check.text()?.contains("Blocked"));
    assert!(app.stub_model.requests().is_empty());
    q["model"] = json!("auto");
    q["retrieval"]["reviewer"] = Value::Null;
    let out = events(&app, q).await?;
    assert!(matches!(out.last(), Some(AnswerEvent::Failed { .. })));
    let calls = app.stub_model.requests();
    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .all(|c| c.request.context.model.starts_with("nvidia/"))
    );
    Ok(())
}

#[tokio::test]
async fn unsupported_detail_is_rejected_before_the_remote_reviewer() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    let app = TestApp::builder()
        .settings(free_settings)
        .stub_model(StubLanguageModel::new().with_json(json!({
            "action":"answer","value":"Participants completed anonymous online questionnaires","ids":[1]
        })))
        .build()?;
    let (topic, paper) = seed_papers(
        &app,
        [
            "Participants completed anonymous online questionnaires.",
            "Participants completed online questionnaires.",
        ],
    )
    .await?;
    let out = events(
        &app,
        request(
            topic,
            paper,
            ChatModel::Gemini,
            "How did the team collect data?",
        ),
    )
    .await?;
    assert!(
        matches!(out.last(), Some(AnswerEvent::Completed {
        outcome: Outcome::NotFound, citations, ..
    }) if citations.is_empty()),
        "{out:?}"
    );
    assert_eq!(app.stub_model.requests().len(), 1);
    Ok(())
}

#[tokio::test]
async fn independent_reader_never_receives_draft_or_approves_foreign_ids() -> TestResult {
    let _router = CHAT_RENDER.read().await;
    for (reviewer, id, verdict) in [
        (ChatModel::Groq, 1, "publish"),
        (ChatModel::GlmFree, 1, "abstain"),
        (ChatModel::Gemini, 99, "publish"),
    ] {
        let stub = StubLanguageModel::new()
            .with_json(json!({"action":"answer","value":"Solar flare","ids":[1]}))
            .with_json(
                json!({"subject":"solar","relation":"topic","finding":"flare","ids":[id],"gap":""}),
            )
            .with_json(json!({"verdict":verdict,"gap":""}));
        let app = TestApp::builder()
            .settings(free_settings)
            .stub_model(stub)
            .build()?;
        let (topic, paper) = seed(&app).await?;
        let out = events(
            &app,
            request(
                topic,
                paper,
                reviewer,
                "What does the solar flare paper discuss?",
            ),
        )
        .await?;
        let calls = app.stub_model.requests();
        let [first, blind, rest @ ..] = calls.as_slice() else {
            return Err(format!("missing blind read: {out:?}").into());
        };
        assert_eq!(first.request.context.model, NVIDIA_SUPER);
        assert_eq!(blind.request.context.model, reviewer.id());
        let [InputMessage::User(text)] = blind.request.input.as_slice() else {
            return Err("missing evidence".into());
        };
        let packet: Value = serde_json::from_str(text)?;
        assert_eq!(packet.as_object().map(|o| o.len()), Some(2));
        assert!(packet.get("candidate").is_none() && packet.get("question").is_some());
        assert_eq!(packet["evidence"][0]["quote"], "Solar flare");
        if id == 99 {
            assert!(rest.is_empty() && matches!(out.last(), Some(AnswerEvent::Failed { .. })));
        } else {
            let [review] = rest else {
                return Err("missing review".into());
            };
            assert_eq!(review.request.context.model, reviewer.id());
            assert!(
                matches!(review.request.input.as_slice(),[InputMessage::User(d)] if d.contains("independent_read") && d.contains("candidate"))
            );
            let expected = if verdict == "publish" {
                Outcome::Answered
            } else {
                Outcome::NotFound
            };
            assert!(
                matches!(out.last(),Some(AnswerEvent::Completed{outcome,..}) if *outcome==expected)
            );
        }
    }
    Ok(())
}
