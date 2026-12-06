use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::CreateBudgetPlanBody;
use crate::services::budgets;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list).post(create))
        .route("/{id}", put(update).delete(delete))
        .route("/{id}/favorite", put(favorite))
}

async fn list(State(state): State<AppState>, user: CurrentUser) -> AppResult<impl IntoResponse> {
    Ok(Json(budgets::list(&state, user.id()).await?))
}

async fn create(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<CreateBudgetPlanBody>,
) -> AppResult<impl IntoResponse> {
    Ok((
        StatusCode::CREATED,
        Json(budgets::create(&state, user.id(), body).await?),
    ))
}

async fn update(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
    JsonBody(body): JsonBody<CreateBudgetPlanBody>,
) -> AppResult<impl IntoResponse> {
    Ok(Json(budgets::update(&state, user.id(), &id, body).await?))
}

async fn favorite(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    budgets::set_favorite(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete(
    State(state): State<AppState>,
    user: CurrentUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    budgets::delete(&state, user.id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
