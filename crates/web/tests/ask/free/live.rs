//! Opt-in comparison on synthetic evidence, never opens the user's database.
use super::*;
use futures::{future::BoxFuture, stream::BoxStream};
use llm::{
    nvidia::Nvidia,
    traits::{
        GenerationRequest, JsonResponse, JsonSchema, LanguageModel, ModelError, ModelInfo,
        TextEvent,
    },
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

struct FixedDraft {
    draft: StubLanguageModel,
    client: Arc<Nvidia>,
    calls: AtomicUsize,
}

impl LanguageModel for FixedDraft {
    fn stream_text(&self, r: GenerationRequest) -> BoxStream<'_, Result<TextEvent, ModelError>> {
        self.draft.stream_text(r)
    }
    fn list_models(&self) -> BoxFuture<'_, Result<Vec<ModelInfo>, ModelError>> {
        self.draft.list_models()
    }
    fn fits_prompt<'a>(&'a self, r: &'a GenerationRequest) -> BoxFuture<'a, bool> {
        self.client.fits_prompt(r)
    }
    fn generate_json(
        &self,
        r: GenerationRequest,
        schema: JsonSchema,
    ) -> BoxFuture<'_, Result<JsonResponse, ModelError>> {
        if !matches!(schema.name.as_str(), "blind_read" | "review") {
            return self.draft.generate_json(r, schema);
        }
        self.calls.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move {
            let (result, trace) = llm::timing::capture(self.client.generate_json(r, schema)).await;
            if result.is_err()
                && let Ok(metrics) = serde_json::to_string(&trace)
            {
                println!("Reviewer failure {metrics}");
            }
            result
        })
    }
}

fn confirmed_client() -> TestResult<(ChatModel, Arc<Nvidia>)> {
    let reviewer = match std::env::var("PAPER_GRAPH_FREE_REVIEW").as_deref() {
        Ok("gemini") => ChatModel::Gemini,
        Ok("glm") => ChatModel::GlmFree,
        Ok("groq") => ChatModel::Groq,
        Ok("nvidia") => ChatModel::Super,
        _ => return Err("select one confirmed free provider".into()),
    };
    let temp = tempfile::tempdir()?;
    std::fs::write(
        temp.path().join("paper-graph.toml"),
        "[models]\nprovider='nvidia'\nfree_only=true",
    )?;
    let config = paper_graph_web::config::load(Some(temp.path().to_owned()))?;
    let mut client = Nvidia::new(config.secrets.model_key(&config.settings.models))?;
    client.configure_chat(&config.secrets.chat);
    client.enable_free_only();
    Ok((reviewer, Arc::new(client)))
}

#[tokio::test]
#[ignore = "requires confirmed free NVIDIA and reviewer accounts, sends synthetic evidence"]
async fn generate_and_review() -> TestResult {
    let (reviewer, client) = confirmed_client()?;
    let mut app = TestApp::builder().settings(free_settings).build()?;
    app.state.model = client;
    app.router = paper_graph_web::server::build_router(app.state.clone());
    let source = "The team closed the window in the morning and reopened it in the afternoon.";
    let (topic, paper) = seed_papers(&app, ["They reopened it in the evening.", source]).await?;
    let out = tokio::time::timeout(
        Duration::from_secs(150),
        events(
            &app,
            request(
                topic,
                paper,
                reviewer,
                "When did the team reopen the window?",
            ),
        ),
    )
    .await??;
    let Some(AnswerEvent::Completed {
        outcome: Outcome::Answered,
        citations,
        flags,
    }) = out.last()
    else {
        return Err(format!("No answer: {:?}", out.last()).into());
    };
    let answer: String = out
        .iter()
        .filter_map(|e| match e {
            AnswerEvent::Delta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    println!("Synthetic answer with {reviewer:?}: {answer}");
    let text = answer.to_lowercase();
    assert!(text.contains("afternoon") && !text.contains("evening"));
    assert!(flags.is_empty());
    assert!(
        matches!(citations.as_slice(), [c] if c.paper_id == Some(paper)
        && c.passage_id.is_some() && c.quote == source && answer.contains(&c.marker))
    );
    Ok(())
}

#[tokio::test]
#[ignore = "explicit free account confirmation required, sends synthetic evidence"]
async fn compare_free_reviewers() -> TestResult {
    let (reviewer, client) = confirmed_client()?;
    let cases: Vec<Value> = serde_json::from_str(include_str!(
        "../../../../../specs/053-verify-cited-claims/holdout.json"
    ))?;
    let mut matched = 0;
    for id in [
        "vi-right",
        "added-detail",
        "vi-time",
        "wrong-arm",
        "right-arm",
        "measured",
    ] {
        let case = cases.iter().find(|c| c["id"] == id).ok_or("missing case")?;
        let claim = case["candidate"]
            .as_str()
            .and_then(|text| text.split_once(" [S1]"))
            .ok_or("missing draft")?
            .0;
        let mut app = TestApp::builder().settings(free_settings).build()?;
        let draft = StubLanguageModel::new()
            .with_json(json!({"action":"answer","value":claim,"ids":[1]}))
            .with_json(json!({"action":"abstain","value":"","ids":[]}));
        let model = Arc::new(FixedDraft {
            draft,
            client: client.clone(),
            calls: AtomicUsize::new(0),
        });
        app.state.model = model.clone();
        app.router = paper_graph_web::server::build_router(app.state.clone());
        let (topic, paper) = seed_papers(
            &app,
            [
                "Outside scope",
                case["evidence"]["S1"].as_str().ok_or("missing source")?,
            ],
        )
        .await?;
        let start = Instant::now();
        let out = tokio::time::timeout(
            Duration::from_secs(90),
            events(
                &app,
                request(
                    topic,
                    paper,
                    reviewer,
                    case["question"].as_str().ok_or("missing question")?,
                ),
            ),
        )
        .await??;
        let calls = model.calls.load(Ordering::Relaxed);
        let Some(AnswerEvent::Completed {
            outcome, citations, ..
        }) = out.last()
        else {
            return Err(format!(
                "{reviewer:?} {id} failed after {calls} review calls: {:?}",
                out.last()
            )
            .into());
        };
        let accepted = *outcome == Outcome::Answered;
        assert_eq!(accepted, !citations.is_empty());
        if accepted {
            assert!(
                matches!(citations.as_slice(), [c] if c.paper_id == Some(paper)
                && c.passage_id.is_some() && c.quote == case["evidence"]["S1"])
            );
        }
        if case["expected"] == accepted {
            matched += 1;
        }
        println!(
            "{reviewer:?} case={id} expected={} accepted={accepted} calls={calls} ms={}",
            case["expected"],
            start.elapsed().as_millis()
        );
        if id == "added-detail" {
            assert_eq!(calls, 0, "unsupported insertion must stop before review");
            assert_eq!(*outcome, Outcome::NotFound);
        } else if *outcome == Outcome::Error || calls == 0 {
            return Err("no usable review".into());
        }
        if reviewer != ChatModel::Super && id != "measured" {
            tokio::time::sleep(Duration::from_secs(31)).await;
        }
    }
    assert_eq!(matched, 6);
    Ok(())
}
