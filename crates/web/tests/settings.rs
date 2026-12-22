//! Changes to settings apply to subsequent requests and survive a restart.
#![cfg(feature = "ssr")]
mod support;
use serde_json::{Value, json};
use support::{TestApp, TestResult};

#[tokio::test]
async fn validates_persists_and_reports_public_settings() -> TestResult {
    let app = TestApp::builder().openai_key_configured(false).build()?;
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
