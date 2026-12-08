use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::{GoalCheckInBody, SaveGoalBody};
use crate::services::goals;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", put(update).delete(delete))
        .route("/{id}/check-in", put(check_in))
}

async fn list(State(state): State<AppState>, user: CurrentUser) -> AppResult<impl IntoResponse> {
    Ok(Json(goals::list(&state, user.id()).await?))
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<SaveGoalBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(goals::create(&state, user.id(), body).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<SaveGoalBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(goals::update(&state, user.id(), &id, body).await?))
}

/// This month's answer to "did you put that money aside?".
async fn check_in(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<GoalCheckInBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(goals::check_in(&state, user.id(), &id, body).await?))
}

async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    goals::delete(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
