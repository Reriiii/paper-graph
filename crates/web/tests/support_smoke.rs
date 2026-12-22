#![cfg(feature = "ssr")]

mod support;

use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderValue, Request, StatusCode, header},
    routing::{get, post},
};
use domain::enums::UsageOperation;
use llm::{
    stub::{RecordedCall, StubLanguageModel},
    traits::{CallContext, GenerationRequest, InputMessage, JsonSchema, LanguageModel},
};
use serde_json::{Value, json};
use tower::ServiceExt;

use support::{TestApp, TestResult};

#[tokio::test]
async fn get_renders_home_using_the_overridden_port() -> TestResult {
    let app = TestApp::builder()
        .settings(|settings| settings.server.port = 8123)
        .build()?;

    let response = app.get("/").await?;

    assert_eq!(response.status, StatusCode::OK);
    assert!(response.text()?.contains("paper-graph"));
    assert_eq!(app.state.leptos_options.site_addr.port(), 8123);
    Ok(())
}

#[tokio::test]
async fn router_rejects_requests_without_a_host() -> TestResult {
    let app = TestApp::builder().build()?;
    let request = Request::get("/").body(Body::empty())?;

    let response = app.router.clone().oneshot(request).await?;

    assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST);
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn stalled_page_reports_the_route_without_query_data() -> TestResult {
    let mut app = TestApp::builder().build()?;
    app.router = app
        .router
        .route("/stalled", get(std::future::pending::<()>));
    let error = app
        .get("/stalled?paper=42")
        .await
        .err()
        .ok_or("expected timeout")?;
    assert_eq!(error.to_string(), "GET /stalled timed out");
    Ok(())
}

#[tokio::test]
async fn post_helpers_encode_payloads_and_set_local_headers() -> TestResult {
    let mut app = TestApp::builder().build()?;
    app.router = app.router.route(
        "/test-echo",
        post(|headers: HeaderMap, body: Bytes| async { (headers, body) }),
    );

    let payload = json!({"name": "test + 雪"});
    let json_response = app.post_json("/test-echo", &payload).await?;
    let form_response = app
        .post_form("/test-echo", &[("name", "test + 雪"), ("name", "x&y")])
        .await?;

    for response in [&json_response, &form_response] {
        assert_eq!(response.status, StatusCode::OK);
        assert_eq!(
            response.headers.get(header::HOST),
            Some(&HeaderValue::from_static("127.0.0.1:7878"))
        );
        assert_eq!(
            response.headers.get(header::ORIGIN),
            Some(&HeaderValue::from_static("http://127.0.0.1:7878"))
        );
    }
    assert_eq!(json_response.json::<Value>()?, payload);
    assert_eq!(
        json_response.headers.get(header::CONTENT_TYPE),
        Some(&HeaderValue::from_static("application/json"))
    );
    assert_eq!(form_response.text()?, "name=test+%2B+%E9%9B%AA&name=x%26y");
    assert_eq!(
        form_response.headers.get(header::CONTENT_TYPE),
        Some(&HeaderValue::from_static(
            "application/x-www-form-urlencoded"
        ))
    );
    Ok(())
}

#[tokio::test]
async fn typed_stub_handle_observes_the_shared_script() -> TestResult {
    let first = json!({"answer": 42});
    let second = json!({"answer": 43});
    let app = TestApp::builder()
        .stub_model(
            StubLanguageModel::new()
                .with_json(first.clone())
                .with_json(second.clone()),
        )
        .build()?;
    let (request, schema) = generation_call(&app);

    let state_response = app
        .state
        .model
        .generate_json(request.clone(), schema.clone())
        .await?;
    let stub_response = app
        .stub_model
        .generate_json(request.clone(), schema.clone())
        .await?;

    let call = RecordedCall {
        request,
        schema: Some(schema),
    };
    assert_eq!(state_response.value, first);
    assert_eq!(stub_response.value, second);
    assert_eq!(app.stub_model.requests(), [call.clone(), call]);
    Ok(())
}

#[tokio::test]
async fn temp_database_is_migrated_and_uses_wal() -> TestResult {
    let app = TestApp::builder().build()?;

    assert!(app.state.data_dir.join("paper-graph.db").is_file());
    let (version, mode): (i64, String) = app
        .state
        .db
        .call(|db| {
            Ok((
                db.pragma_query_value(None, "user_version", |row| row.get(0))?,
                db.pragma_query_value(None, "journal_mode", |row| row.get(0))?,
            ))
        })
        .await?;
    assert_eq!(version, 6);
    assert_eq!(mode, "wal");
    Ok(())
}

#[tokio::test]
async fn metered_state_model_records_usage_in_the_app_database() -> TestResult {
    let app = TestApp::builder()
        .stub_model(StubLanguageModel::new().with_json(json!({"answer": 42})))
        .metered(true)
        .build()?;
    let (request, schema) = generation_call(&app);

    let response = app.state.model.generate_json(request, schema).await?;
    let (operation, model, input, output, cost): (String, String, u32, u32, f64) = app
        .state
        .db
        .call(|db| {
            Ok(db.query_row(
                "SELECT operation, model, input_tokens, output_tokens, estimated_cost_usd
                 FROM usage_record",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )?)
        })
        .await?;

    assert_eq!(operation, UsageOperation::Answer.as_str());
    assert_eq!(model, response.usage.model);
    assert_eq!(input, response.usage.input_tokens);
    assert_eq!(output, response.usage.output_tokens);
    assert!(cost > 0.0);
    assert_eq!(app.stub_model.requests().len(), 1);
    Ok(())
}

fn generation_call(app: &TestApp) -> (GenerationRequest, JsonSchema) {
    let request = GenerationRequest {
        context: CallContext {
            model: app.state.settings.models.answer_model.clone(),
            operation: UsageOperation::Answer,
            topic_id: None,
        },
        instructions: "Return an answer.".into(),
        input: vec![InputMessage::User("What is six times seven?".into())],
    };
    let schema = JsonSchema {
        name: "answer".into(),
        schema: json!({"type": "object", "properties": {"answer": {"type": "integer"}}}),
        strict: true,
    };
    (request, schema)
}
