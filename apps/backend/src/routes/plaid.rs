use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::json;

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::{CreateLinkTokenBody, ExchangePublicTokenBody};
use crate::services::plaid;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/state", get(connection_state))
        .route("/link-token", post(link_token))
        .route("/exchange-public-token", post(exchange_public_token))
        .route("/sync", post(sync))
        .route("/connection", delete(disconnect))
}

async fn connection_state(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<impl IntoResponse> {
    Ok(Json(plaid::connection_state(&state, user.id()).await?))
}

async fn link_token(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateLinkTokenBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        plaid::create_link_token(
            &state,
            user.id(),
            body.country_code.as_deref(),
            body.item_id.as_deref(),
        )
        .await?,
    ))
}

async fn exchange_public_token(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<ExchangePublicTokenBody>,
) -> AppResult<impl IntoResponse> {
    let connection =
        plaid::exchange_public_token(&state, user.id(), body.public_token, body.institution_name)
            .await?;
    Ok(Json(connection))
}

async fn sync(State(state): State<AppState>, user: CurrentUser) -> AppResult<impl IntoResponse> {
    Ok(Json(plaid::sync_all(&state, user.id()).await?))
}

/// `?itemId=...` disconnects one bank; without it, every bank is disconnected.
async fn disconnect(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): Query<HashMap<String, String>>,
) -> AppResult<impl IntoResponse> {
    let item_id = query
        .get("itemId")
        .map(|v| v.trim())
        .filter(|v| !v.is_empty());
    plaid::disconnect(&state, user.id(), item_id).await?;
    Ok(Json(json!({ "connected": false })))
}
