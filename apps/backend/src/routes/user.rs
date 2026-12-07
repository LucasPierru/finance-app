use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, put};
use axum::{Json, Router};

use crate::error::AppResult;
use crate::extract::{CurrentUser, JsonBody};
use crate::models::UpdateOnboardingBody;
use crate::repositories::users;
use crate::services::finance;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/finance", get(financial_profile))
        .route("/onboarding", put(update_onboarding))
}

/// Revenues, costs, categories and investment settings in one response.
async fn financial_profile(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<impl IntoResponse> {
    Ok(Json(finance::financial_profile(&state, user.id()).await?))
}

/// Finishes (or reopens) the first-run setup.
async fn update_onboarding(
    State(state): State<AppState>,
    user: CurrentUser,
    JsonBody(body): JsonBody<UpdateOnboardingBody>,
) -> AppResult<impl IntoResponse> {
    users::set_onboarding_finished(&state.db, user.id(), body.finished).await?;
    Ok(StatusCode::NO_CONTENT)
}
