use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::ManualAssetBody;
use crate::services::net_worth;
use crate::state::AppState;

/// `/v1/net-worth`
pub fn router() -> Router<AppState> {
    Router::new().route("/", get(summary))
}

/// `/v1/assets`: manual assets and debts.
pub fn assets_router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", put(update).delete(delete))
}

#[derive(Deserialize)]
struct RangeQuery {
    range: Option<String>,
}

async fn summary(
    State(state): State<AppState>,
    user: CurrentUser,
    Query(query): Query<RangeQuery>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        net_worth::get(&state, user.id(), query.range.as_deref()).await?,
    ))
}

async fn list(State(state): State<AppState>, user: CurrentUser) -> AppResult<impl IntoResponse> {
    Ok(Json(
        crate::repositories::net_worth::list_manual(&state.db, user.id()).await?,
    ))
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<ManualAssetBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(net_worth::create_manual(&state, user.id(), body).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<ManualAssetBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(
        net_worth::update_manual(&state, user.id(), &id, body).await?,
    ))
}

async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    net_worth::delete_manual(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
