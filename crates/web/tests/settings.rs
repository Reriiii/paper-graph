//! Changes to settings apply to subsequent requests and survive a restart.
#![cfg(feature = "ssr")]
mod support;
use serde_json::{Value, json};
use support::{TestApp, TestResult};

#[tokio::test]
async fn live_checks_use_synthetic_requests_and_isolate_failures() -> TestResult {
    use domain::settings::{
        BGE_M3, COHERE_RERANK, ModelProvider, NVIDIA_CHAT, NVIDIA_EMBED, NVIDIA_RERANK,
        NVIDIA_SUPER,
    };
    use llm::{stub::StubLanguageModel, traits::ModelError};
    let app = TestApp::builder()
        .settings(|s| s.models.provider = ModelProvider::Nvidia)
        .stub_model(
            StubLanguageModel::new()
                .with_json(json!({"ok":true}))
                .with_error(ModelError::RateLimited { retry_after: None }),
        )
        .build()?;
    assert!(
        !app.post_json("/api/check_chat_model", &json!({"id":"unknown"}))
            .await?
            .status
            .is_success()
    );
    for (id, expected) in [
        (NVIDIA_SUPER, "Active"),
        (NVIDIA_CHAT, "Rate limited"),
        (NVIDIA_EMBED, "Active"),
        (BGE_M3, "Active"),
        (NVIDIA_RERANK, "Unavailable"),
        (COHERE_RERANK, "Key missing"),
    ] {
        let payload = json!({"id":id});
        let result = app
            .post_json("/api/check_chat_model", &payload)
            .await?
            .json::<Value>()?;
        assert_eq!(result["id"], id);
        assert_eq!(
            result,
            app.post_json("/api/check_chat_model", &payload)
                .await?
                .json::<Value>()?
        );
        assert_eq!(result["status"], expected);
        assert!(result["elapsed_ms"].is_u64());
    }
    let calls = app.stub_model.requests();
    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .all(|call| call.request.context.topic_id.is_none()
                && call.request.input == [llm::traits::InputMessage::User("Health check".into())])
    );
    Ok(())
}

#[tokio::test]
async fn ocr_changes_apply_to_new_extractions() -> TestResult {
    let app = TestApp::builder().build()?;
    for disabled in [true, false] {
        assert!(
            app.post_json("/api/update_settings", &json!({"ocr_disabled":disabled}))
                .await?
                .status
                .is_success()
        );
        let (saved, status) = app
            .post_json("/api/ocr_status", &json!({}))
            .await?
            .json::<(bool, String)>()?;
        assert_eq!(saved, disabled);
        assert!(!status.is_empty());
        assert_eq!(
            app.state
                .ocr_disabled
                .load(std::sync::atomic::Ordering::Relaxed),
            disabled
        );
    }
    Ok(())
}

#[tokio::test]
async fn validates_persists_and_reports_public_settings() -> TestResult {
    let app = TestApp::builder().openai_key_configured(false).build()?;
    assert!(
        !app.post_json(
            "/api/check_chat_model",
            &json!({"id":domain::settings::NVIDIA_CHAT})
        )
        .await?
        .status
        .is_success()
    );
    assert!(app.stub_model.requests().is_empty());
    let before = app
        .post_json("/api/get_settings", &json!({}))
        .await?
        .json::<Value>()?;
    assert_eq!(before["openai_key_configured"], false);
    assert_eq!(before["graph"]["assisted_chat"], false);
    assert_eq!(before["nvidia_key_configured"], false);
    assert_eq!(before["cohere_key_configured"], false);
    assert!(before["chat_retrieval"].is_null());
    assert_eq!(before.as_object().map(|o| o.len()), Some(9));
    let path = app.state.data_dir.join("paper-graph.toml");
    std::fs::write(&path, "[server]\nport = 8123\nunknown = 42\n")?;
    for bad in [
        json!({"answer_model":"unpriced"}),
        json!({"monthly_limit_usd":-1}),
    ] {
        assert!(
            !app.post_json("/api/update_settings", &bad)
                .await?
                .status
                .is_success()
        );
    }
    assert!(
        app.post_json("/api/update_settings", &json!({"monthly_limit_usd":4.0}))
            .await?
            .status
            .is_success()
    );
    let doc: toml::Table = std::fs::read_to_string(&path)?.parse()?;
    assert_eq!(doc["server"]["unknown"].as_integer(), Some(42));
    assert_eq!(doc["budget"]["monthly_limit_usd"].as_float(), Some(4.0));
    let usage = app
        .post_json("/api/usage_summary", &json!({"period":"2026-02"}))
        .await?
        .json::<Value>()?;
    assert_eq!(usage["remaining_usd"], 4.0);
    assert!(
        !app.post_json("/api/usage_summary", &json!({"period":"2026-13"}))
            .await?
            .status
            .is_success()
    );
    let check = app
        .post_json("/api/check_models", &json!({}))
        .await?
        .json::<Value>()?;
    assert_eq!(check["answer_model_ok"], false);
    assert!(app.stub_model.requests().is_empty());
    Ok(())
}

#[tokio::test]
async fn settings_edits_preserve_an_explicit_graph_retrieval_opt_in() -> TestResult {
    let app = TestApp::builder()
        .settings(|settings| settings.graph.assisted_chat = true)
        .build()?;
    let path = app.state.data_dir.join("paper-graph.toml");
    std::fs::write(&path, "[graph]\nassisted_chat = true\n")?;
    let before = app
        .post_json("/api/get_settings", &json!({}))
        .await?
        .json::<Value>()?;
    assert_eq!(before["graph"]["assisted_chat"], true);
    let changed = app
        .post_json(
            "/api/update_settings",
            &json!({"similarity_defaults":{"similar_top_k":4}}),
        )
        .await?;
    assert!(changed.status.is_success());
    let after = app
        .post_json("/api/get_settings", &json!({}))
        .await?
        .json::<Value>()?;
    assert_eq!(after["graph"]["assisted_chat"], true);
    let config: toml::Table = std::fs::read_to_string(path)?.parse()?;
    assert_eq!(config["graph"]["assisted_chat"].as_bool(), Some(true));
    Ok(())
}
