//! Request extractors: things a handler can take as arguments.
//!
//! - `CurrentUser`: the signed-in user. A handler that takes it can't run without a valid token.
//! - `JsonBody<T>`: a JSON body where an empty body means `T::default()` and every error is a
//!   JSON 400 response (axum's built-in `Json` answers with plain text).

use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::StatusCode;
use serde::de::DeserializeOwned;

use crate::cookies::{bearer_token, read_cookie, ACCESS_TOKEN_COOKIE};
use crate::error::AppError;
use crate::jwt::{verify_token, Identity, TokenType};
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct CurrentUser(pub Identity);

impl CurrentUser {
    pub fn id(&self) -> &str {
        &self.0.user_id
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers)
            .or_else(|| read_cookie(&parts.headers, ACCESS_TOKEN_COOKIE))
            .ok_or_else(|| AppError::unauthorized("Authentication required"))?;
        let identity = verify_token(&token, &state.config.jwt_access_secret, TokenType::Access)?;
        Ok(Self(identity))
    }
}

pub struct JsonBody<T>(pub T);

impl<S, T> FromRequest<S> for JsonBody<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Default,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state).await.map_err(|rejection| {
            let status = rejection.status();
            let message = if status == StatusCode::PAYLOAD_TOO_LARGE {
                "Request body is too large".to_string()
            } else {
                rejection.body_text()
            };
            AppError::new(status, message)
        })?;

        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Self(T::default()));
        }

        let invalid = |error: serde_json::Error| {
            AppError::bad_request(format!("Invalid request body: {error}"))
        };
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(invalid)?;
        if value.is_null() {
            return Ok(Self(T::default()));
        }
        serde_json::from_value(value).map(Self).map_err(invalid)
    }
}
