#![cfg(feature = "ssr")]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, Version, header, request::Builder},
    middleware::from_fn_with_state,
    response::Response,
    routing::get,
};
use paper_graph_web::guard::{GuardConfig, localhost_guard};
use tower::ServiceExt;

const HOST: &str = "localhost:7878";
const FOREIGN: &str = "http://attacker.example:7878";

async fn send(request: Builder) -> Response {
    let app = Router::new()
        .route("/", get(async || "read").post(async || "write"))
        .layer(from_fn_with_state(
            GuardConfig { port: 7878 },
            localhost_guard,
        ));
    #[expect(clippy::expect_used, reason = "invalid test setup must fail the test")]
    let request = request.body(Body::empty()).expect("valid test request");
    let Ok(response) = app.oneshot(request).await;
    response
}

#[tokio::test]
async fn accepts_both_local_authorities() {
    for host in [HOST, "127.0.0.1:7878", "LoCaLhOsT:7878"] {
        let response = send(Request::get("/").header(header::HOST, host)).await;
        assert_eq!(response.status(), StatusCode::OK, "{host}");
    }
}

#[tokio::test]
async fn rejects_rebinding_and_invalid_authorities_without_reflection() {
    for host in [
        "attacker.example:7878",
        "localhost.evil.com:7878",
        "127.0.0.1.evil.com:7878",
        "0.0.0.0:7878",
        "[::1]:7878",
        "localhost.:7878",
        "user@localhost:7878",
        "localhost:7878@attacker.example:7878",
        "localhost",
        "127.0.0.1",
        "localhost:7879",
        "localhost:bad",
        "",
    ] {
        let response = send(Request::get("/").header(header::HOST, host)).await;
        assert_eq!(response.status(), StatusCode::MISDIRECTED_REQUEST, "{host}");
        let body = to_bytes(response.into_body(), 64)
            .await
            .expect("short fixed body");
        assert_eq!(body, "Misdirected Request");
    }
}

#[tokio::test]
async fn uri_authority_is_only_a_fallback_for_absent_host() {
    let local = "http://localhost:7878/";
    let response = send(Request::get(local).version(Version::HTTP_2)).await;
    assert_eq!(response.status(), StatusCode::OK);
    for request in [
        Request::get("/"),
        Request::get(FOREIGN).version(Version::HTTP_2),
        Request::get(local).header(header::HOST, "attacker.example:7878"),
        Request::get(local).header(header::HOST, b"\xff".as_slice()),
        Request::get(local)
            .header(header::HOST, HOST)
            .header(header::HOST, HOST),
    ] {
        assert_eq!(
            send(request).await.status(),
            StatusCode::MISDIRECTED_REQUEST
        );
    }
}

fn post() -> Builder {
    Request::post("/").header(header::HOST, HOST)
}

#[tokio::test]
async fn post_accepts_local_or_absent_origin() {
    assert_eq!(send(post()).await.status(), StatusCode::OK);
    for origin in ["http://LocalHost:7878", "http://127.0.0.1:7878"] {
        let response = send(post().header(header::ORIGIN, origin)).await;
        assert_eq!(response.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn writes_reject_foreign_origins_without_reflection() {
    for method in ["POST", "PUT", "PATCH", "DELETE"] {
        for origin in [FOREIGN, "null", "http://localhost:7879"] {
            let request = Request::builder()
                .method(method)
                .uri("/")
                .header(header::HOST, HOST)
                .header(header::ORIGIN, origin);
            let response = send(request).await;
            assert_eq!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{method} {origin}"
            );
            let body = to_bytes(response.into_body(), 64)
                .await
                .expect("short fixed body");
            assert_eq!(body, "Forbidden");
        }
    }
}

#[tokio::test]
async fn rejects_invalid_or_ambiguous_origin_and_cross_site_metadata() {
    let local = "http://localhost:7878";
    for request in [
        post().header(header::ORIGIN, b"\xff".as_slice()),
        post()
            .header(header::ORIGIN, local)
            .header(header::ORIGIN, FOREIGN),
        post().header("sec-fetch-site", "cross-site"),
        post()
            .header(header::ORIGIN, local)
            .header("sec-fetch-site", "cross-site"),
    ] {
        assert_eq!(send(request).await.status(), StatusCode::FORBIDDEN);
    }
}

#[tokio::test]
async fn foreign_get_can_read_but_cannot_upgrade_to_websocket() {
    let read = || {
        Request::get("/")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, FOREIGN)
    };
    assert_eq!(send(read()).await.status(), StatusCode::OK);
    let upgrade = read()
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "WebSocket");
    assert_eq!(send(upgrade).await.status(), StatusCode::FORBIDDEN);
}
