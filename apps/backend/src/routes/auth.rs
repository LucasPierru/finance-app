use std::time::Duration;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{middleware, Json, Router};
use serde_json::json;

use crate::cookies::{cleared_cookies, read_cookie, session_cookies, REFRESH_TOKEN_COOKIE};
use crate::error::{AppError, AppResult};
use crate::extract::{CurrentUser, JsonBody};
use crate::models::{LogoutBody, RefreshBody, RegisterBody, RequestCodeBody, VerifyCodeBody};
use crate::rate_limit::{rate_limit, RateLimiter};
use crate::repositories::users;
use crate::services::auth::{self as auth_service, Session};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    // Shared by the endpoints that send or check a code: 5 attempts per IP every 15 minutes.
    // Registering sends a code too, so it's limited the same way (or it could flood an inbox).
    let code_limiter = RateLimiter::new(5, Duration::from_secs(15 * 60));

    let code_routes = Router::new()
        .route("/register", post(register))
        .route("/request-code", post(request_code))
        .route("/verify-code", post(verify_code))
        .route_layer(middleware::from_fn_with_state(code_limiter, rate_limit));

    Router::new()
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .merge(code_routes)
}

fn session_response(state: &AppState, session: Session) -> AppResult<impl IntoResponse> {
    let cookies = session_cookies(&state.config, &session.access_token, &session.refresh_token)?;
    Ok((cookies, Json(json!({ "user": session.user }))))
}

async fn register(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<RegisterBody>,
) -> AppResult<impl IntoResponse> {
    auth_service::register(&state, body).await?;
    Ok((
        StatusCode::CREATED,
        Json(
            json!({ "message": "Registration details saved. A sign-in code has been sent to your email." }),
        ),
    ))
}

async fn request_code(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<RequestCodeBody>,
) -> AppResult<impl IntoResponse> {
    auth_service::request_code(&state, body.email).await?;
    Ok(Json(
        json!({ "message": "If the email address is valid, a sign-in code has been sent." }),
    ))
}

async fn verify_code(
    State(state): State<AppState>,
    JsonBody(body): JsonBody<VerifyCodeBody>,
) -> AppResult<impl IntoResponse> {
    let session = auth_service::verify_code(&state, body.email, body.code).await?;
    session_response(&state, session)
}

async fn refresh(
    State(state): State<AppState>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<RefreshBody>,
) -> AppResult<impl IntoResponse> {
    let token = body
        .refresh_token
        .or_else(|| read_cookie(&headers, REFRESH_TOKEN_COOKIE));
    let session = auth_service::refresh(&state, token).await?;
    session_response(&state, session)
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    JsonBody(body): JsonBody<LogoutBody>,
) -> AppResult<impl IntoResponse> {
    let token = body
        .refresh_token
        .or_else(|| read_cookie(&headers, REFRESH_TOKEN_COOKIE));
    auth_service::logout(&state, token).await?;
    Ok((
        cleared_cookies(&state.config)?,
        Json(json!({ "success": true })),
    ))
}

/// The signed-in user's full profile.
async fn me(State(state): State<AppState>, user: CurrentUser) -> AppResult<impl IntoResponse> {
    let profile = users::get_by_id(&state.db, user.id())
        .await?
        .ok_or_else(|| AppError::unauthorized("User no longer exists"))?;
    Ok(Json(json!({ "user": profile })))
}
