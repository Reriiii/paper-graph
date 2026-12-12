//! Localhost request checks for the loopback-only HTTP server.

use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

/// Local listener settings used to validate request authorities and origins.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GuardConfig {
    /// The actual port bound by the HTTP server.
    pub port: u16,
}

/// Rejects non-local authorities on all routes and foreign origins on writes and
/// WebSocket upgrades. Clients can omit Origin, but an explicit cross-site
/// Sec-Fetch-Site still blocks those requests.
///
/// # Examples
///
/// ```
/// use axum::{Router, middleware::from_fn_with_state, routing::get};
/// use paper_graph_web::guard::{GuardConfig, localhost_guard};
///
/// let app: Router = Router::new()
///     .route("/", get(async || "ok"))
///     .layer(from_fn_with_state(GuardConfig { port: 7878 }, localhost_guard));
/// ```
pub async fn localhost_guard(
    State(guard): State<GuardConfig>,
    req: Request,
    next: Next,
) -> Response {
    if !request_host(&req).is_some_and(|host| host_allowed(host, guard.port)) {
        return (StatusCode::MISDIRECTED_REQUEST, "Misdirected Request").into_response();
    }
    if requires_origin_check(&req) && !has_local_context(req.headers(), guard.port) {
        return (StatusCode::FORBIDDEN, "Forbidden").into_response();
    }
    next.run(req).await
}

fn request_host(req: &Request) -> Option<&str> {
    let mut hosts = req.headers().get_all(header::HOST).iter();
    match hosts.next() {
        // HTTP/2 can supply only :authority. Never fall back for an invalid Host.
        None => req.uri().authority().map(|authority| authority.as_str()),
        Some(host) if hosts.next().is_none() => host.to_str().ok(),
        Some(_) => None,
    }
}

fn host_allowed(host: &str, port: u16) -> bool {
    let Some((name, supplied_port)) = host.split_once(':') else {
        return false;
    };
    (name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost"))
        && supplied_port == port.to_string()
}

fn origin_allowed(origin: &str, port: u16) -> bool {
    origin
        .strip_prefix("http://")
        .is_some_and(|host| host_allowed(host, port))
}

fn requires_origin_check(req: &Request) -> bool {
    match *req.method() {
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE => true,
        Method::GET => req
            .headers()
            .get_all(header::UPGRADE)
            .iter()
            .any(|value| value.as_bytes().eq_ignore_ascii_case(b"websocket")),
        _ => false,
    }
}

fn has_local_context(headers: &HeaderMap, port: u16) -> bool {
    if headers
        .get_all("sec-fetch-site")
        .iter()
        .any(|value| value.as_bytes().eq_ignore_ascii_case(b"cross-site"))
    {
        return false;
    }
    let mut origins = headers.get_all(header::ORIGIN).iter();
    match origins.next() {
        None => true,
        Some(origin) => {
            origins.next().is_none()
                && origin
                    .to_str()
                    .is_ok_and(|value| origin_allowed(value, port))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_requires_exact_name_and_decimal_port() {
        assert!(host_allowed("LOCALhost:4321", 4321));
        assert!(host_allowed("127.0.0.1:4321", 4321));
        for host in [
            "localhost:04321",
            "localhost:+4321",
            " localhost:4321",
            "localhost:4321 ",
            "localhost:4321:4321",
        ] {
            assert!(!host_allowed(host, 4321), "{host:?}");
        }
    }

    #[test]
    fn origin_requires_bare_http_origin_on_listener_port() {
        assert!(origin_allowed("http://LocalHost:80", 80));
        assert!(origin_allowed("http://127.0.0.1:80", 80));
        for origin in [
            "null",
            "https://localhost:80",
            "http://localhost",
            "http://localhost:81",
            "http://localhost:80/",
            "http://user@localhost:80",
            "http://localhost:80?x",
        ] {
            assert!(!origin_allowed(origin, 80), "{origin:?}");
        }
    }
}
