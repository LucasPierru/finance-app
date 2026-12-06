use axum::body::Bytes;
use axum::extract::State;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};

use crate::error::{AppError, AppResult};
use crate::extract::CurrentUser;
use crate::models::UpdateSettingsBody;
use crate::services::finance;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(get_settings).put(update_settings))
}

async fn get_settings(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<impl IntoResponse> {
    Ok(Json(finance::get_settings(&state, user.id()).await?))
}

/// An empty body resets the settings to their defaults; otherwise every field is required.
async fn update_settings(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Bytes,
) -> AppResult<impl IntoResponse> {
    let body: Option<UpdateSettingsBody> = if body.iter().all(u8::is_ascii_whitespace) {
        None
    } else {
        serde_json::from_slice(&body)
            .map_err(|e| AppError::bad_request(format!("Invalid request body: {e}")))?
    };
    Ok(Json(
        finance::update_settings(&state, user.id(), body).await?,
    ))
}
