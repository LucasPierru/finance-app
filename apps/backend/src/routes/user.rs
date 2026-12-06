use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use crate::error::AppResult;
use crate::extract::CurrentUser;
use crate::services::finance;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/finance", get(financial_profile))
}

/// Revenues, costs, categories and investment settings in one response.
async fn financial_profile(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<impl IntoResponse> {
    Ok(Json(finance::financial_profile(&state, user.id()).await?))
}
