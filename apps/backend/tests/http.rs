//! HTTP-level tests that don't need a database: routing, auth checks, error shapes, cookies.
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use finance_backend::config::Config;
use finance_backend::jwt::{create_token, TokenType};
use finance_backend::state::AppState;
use http_body_util::BodyExt;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;

fn test_config() -> Config {
    Config {
        port: 0,
        // Nothing listens here: any test that reached the database would fail.
        database_url: "postgres://nobody:nothing@127.0.0.1:1/none".into(),
        frontend_origin: "http://localhost:5173".into(),
        client_ip_header: None,
        app_name: "Test".into(),
        is_production: false,
        jwt_access_secret: "access-secret".into(),
        jwt_refresh_secret: "refresh-secret".into(),
        access_token_ttl: Duration::from_secs(60),
        refresh_token_ttl: Duration::from_secs(3600),
        auth_code_ttl: Duration::from_secs(600),
        smtp: None,
        plaid: None,
        plaid_token_encryption_secret: "plaid-secret".into(),
    }
}

fn app() -> Router {
    app_with(test_config())
}

fn app_with(config: Config) -> Router {
    let db = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy(&config.database_url)
        .unwrap();
    finance_backend::app(AppState::new(config, db).unwrap()).unwrap()
}

async fn send(request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
    let response = app().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, headers, json)
}

fn get(uri: &str) -> Request<Body> {
    Request::get(uri).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn protected_routes_require_a_token() {
    for uri in [
        "/v1/budgets",
        "/v1/user/finance",
        "/v1/settings",
        "/v1/plaid/state",
        "/v1/transactions",
        "/v1/transactions/summary",
        "/v1/transactions/categories",
        "/v1/auth/me",
    ] {
        let (status, _, body) = send(get(uri)).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}");
        assert_eq!(body["message"], "Authentication required", "{uri}");
    }
}

#[tokio::test]
async fn rejects_forged_and_refresh_tokens_as_access_tokens() {
    let forged = create_token(
        "u",
        "e@x.io",
        TokenType::Access,
        "not-the-secret",
        Duration::from_secs(60),
    )
    .unwrap();
    let refresh = create_token(
        "u",
        "e@x.io",
        TokenType::Refresh,
        "access-secret",
        Duration::from_secs(60),
    )
    .unwrap();
    for token in [forged, refresh] {
        let request = Request::get("/v1/budgets")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let (status, _, _) = send(request).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn valid_cookie_token_passes_auth() {
    // Gets past auth, then fails on the (absent) database: so not 401.
    let token = create_token(
        "u",
        "e@x.io",
        TokenType::Access,
        "access-secret",
        Duration::from_secs(60),
    )
    .unwrap();
    let request = Request::get("/v1/budgets")
        .header(header::COOKIE, format!("access_token={token}"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(request).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(body["message"], "Internal server error");
}

#[tokio::test]
async fn unknown_routes_and_removed_endpoints_are_json_404s() {
    for uri in ["/nope", "/v1/finance/state", "/v1/budget/plans"] {
        let (status, _, body) = send(get(uri)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(body["message"], "Not found");
    }
}

#[tokio::test]
async fn validation_errors_are_json_400s() {
    let invalid_email = Request::post("/v1/auth/request-code")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"email":"not-an-email"}"#))
        .unwrap();
    let (status, _, body) = send(invalid_email).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], "A valid email address is required");

    let malformed = Request::post("/v1/auth/register")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{not json"))
        .unwrap();
    let (status, _, body) = send(malformed).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["message"]
        .as_str()
        .unwrap()
        .starts_with("Invalid request body"));
}

#[tokio::test]
async fn logout_clears_cookies_even_without_a_token() {
    let request = Request::post("/v1/auth/logout")
        .body(Body::empty())
        .unwrap();
    let (status, headers, body) = send(request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
    let cookies: Vec<_> = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap())
        .collect();
    assert_eq!(cookies.len(), 2);
    assert!(cookies
        .iter()
        .all(|c| c.contains("Expires=Thu, 01 Jan 1970") && c.contains("HttpOnly")));
}

#[tokio::test]
async fn health_reports_database_down() {
    let (status, _, body) = send(get("/health")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["message"], "Database unavailable");
}

#[tokio::test]
async fn cors_allows_the_frontend_with_credentials() {
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/v1/budgets")
        .header(header::ORIGIN, "http://localhost:5173")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "PUT")
        .body(Body::empty())
        .unwrap();
    let (_, headers, _) = send(request).await;
    assert_eq!(
        headers[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        "http://localhost:5173"
    );
    assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_CREDENTIALS], "true");
}

#[tokio::test]
async fn behind_a_proxy_each_client_ip_has_its_own_rate_limit() {
    let app = app_with(Config {
        client_ip_header: Some("do-connecting-ip".into()),
        ..test_config()
    });
    let from = |ip: &str| {
        Request::get("/nope")
            .header("do-connecting-ip", ip)
            .body(Body::empty())
            .unwrap()
    };
    for _ in 0..120 {
        let response = app.clone().oneshot(from("203.0.113.1")).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
    let response = app.clone().oneshot(from("203.0.113.1")).await.unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    // Another client behind the same proxy isn't affected.
    let response = app.clone().oneshot(from("203.0.113.2")).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
