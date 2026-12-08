//! Finance app API.
//!
//! Request flow: `routes` (HTTP in/out) → `services` (rules, validation) → `repositories` (SQL).
//! Errors are `error::AppError` everywhere; the API types shared with the frontend are in `models`.

pub mod config;
pub mod cookies;
pub mod crypto;
pub mod db;
pub mod error;
pub mod extract;
pub mod jwt;
pub mod mailer;
pub mod models;
pub mod plaid;
pub mod rate_limit;
pub mod repositories;
pub mod routes;
pub mod services;
pub mod state;

use std::time::Duration;

use anyhow::Context;

use axum::extract::{DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{HeaderValue, Method};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::error::{AppError, AppResult};
use crate::extract::CurrentUser;
use crate::rate_limit::{rate_limit_per_client, resolve_client_ip, ClientLimits, RateLimiter};
use crate::state::AppState;

/// Largest accepted request body.
const BODY_LIMIT_BYTES: usize = 100 * 1024;

/// Builds the whole application.
pub fn app(state: AppState) -> anyhow::Result<Router> {
    let client_ip_header = state
        .config
        .client_ip_header
        .as_deref()
        .map(axum::http::HeaderName::try_from)
        .transpose()
        .context("CLIENT_IP_HEADER is not a valid header name")?;
    let cors = CorsLayer::new()
        .allow_origin(HeaderValue::from_str(&state.config.frontend_origin)?)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([CONTENT_TYPE, AUTHORIZATION]);

    // Every route in here requires a valid access token, checked before the handler runs.
    let protected = Router::new()
        .nest("/v1/assets", routes::net_worth::assets_router())
        .nest("/v1/budgets", routes::budgets::router())
        .nest("/v1/goals", routes::goals::router())
        .nest("/v1/net-worth", routes::net_worth::router())
        .nest("/v1/plaid", routes::plaid::router())
        .nest("/v1/settings", routes::settings::router())
        .nest("/v1/transactions", routes::transactions::router())
        .nest("/v1/user", routes::user::router())
        .route_layer(middleware::from_fn_with_state(state.clone(), require_auth));

    Ok(Router::new()
        .route("/health", get(health))
        .nest("/v1/auth", routes::auth::router())
        .merge(protected)
        .fallback(not_found)
        // Signed in: per user (a page rendered by SvelteKit makes several calls). Otherwise per IP.
        .layer(middleware::from_fn_with_state(
            (
                ClientLimits {
                    users: RateLimiter::new(300, Duration::from_secs(60)),
                    anonymous: RateLimiter::new(120, Duration::from_secs(60)),
                },
                state.clone(),
            ),
            rate_limit_per_client,
        ))
        .layer(middleware::from_fn_with_state(
            client_ip_header,
            resolve_client_ip,
        ))
        .layer(DefaultBodyLimit::max(BODY_LIMIT_BYTES))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state))
}

async fn require_auth(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    let (mut parts, body) = request.into_parts();
    CurrentUser::from_request_parts(&mut parts, &state).await?;
    Ok(next.run(Request::from_parts(parts, body)).await)
}

async fn health(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::error!("health check failed: {error}");
            AppError::new(
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                "Database unavailable",
            )
        })?;
    Ok(Json(json!({ "ok": true })))
}

async fn not_found() -> AppError {
    AppError::not_found("Not found")
}
