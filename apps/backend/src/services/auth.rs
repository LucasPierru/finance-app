//! Passwordless sign-in: email a 6-digit code, exchange it for an access + refresh token pair.

use std::time::Duration;

use chrono::{NaiveDate, Utc};
use sqlx::PgExecutor;

use crate::crypto::{constant_time_eq, generate_verification_code, sha256_hex};
use crate::error::{AppError, AppResult};
use crate::jwt::{create_token, verify_token, TokenType};
use crate::models::{RegisterBody, User};
use crate::repositories::{auth as auth_repo, users};
use crate::state::AppState;

/// How long a refresh token stays usable after it was exchanged, whatever happens to its
/// successor. Several requests can refresh with the same token at once (a reloaded tab, a
/// preload); without this, all but the first get a 401 and the client clears the cookies the first
/// one just set. After it, the old token works only while its successor was never used (the
/// response carrying it was lost): see `auth_repo::rotate_refresh_token`.
pub const REFRESH_ROTATION_GRACE: Duration = Duration::from_secs(30);

pub struct Session {
    pub user: User,
    pub access_token: String,
    pub refresh_token: String,
}

pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// Same rule as `/^[^\s@]+@[^\s@]+\.[^\s@]+$/`: something@something.something, no spaces.
pub fn is_valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let clean = |s: &str| !s.is_empty() && !s.contains('@') && !s.chars().any(char::is_whitespace);
    // The domain needs a dot with at least one character on each side.
    let has_inner_dot = domain
        .char_indices()
        .any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len());
    clean(local) && clean(domain) && has_inner_dot
}

fn require_valid_email(raw: Option<String>) -> AppResult<String> {
    let email = normalize_email(&raw.unwrap_or_default());
    if is_valid_email(&email) {
        Ok(email)
    } else {
        Err(AppError::bad_request("A valid email address is required"))
    }
}

async fn send_new_code(state: &AppState, user: &User) -> AppResult<()> {
    let code = generate_verification_code();
    let expires_at = Utc::now() + state.config.auth_code_ttl;
    auth_repo::store_login_code(
        &state.db,
        &user.id,
        &user.email,
        &sha256_hex(&code),
        expires_at,
    )
    .await?;
    state
        .mailer
        .send_verification_code(&user.email, &code)
        .await?;
    Ok(())
}

async fn issue_session(
    state: &AppState,
    db: impl PgExecutor<'_>,
    user: User,
) -> AppResult<Session> {
    let config = &state.config;
    let access_token = create_token(
        &user.id,
        &user.email,
        TokenType::Access,
        &config.jwt_access_secret,
        config.access_token_ttl,
    )?;
    let refresh_token = create_token(
        &user.id,
        &user.email,
        TokenType::Refresh,
        &config.jwt_refresh_secret,
        config.refresh_token_ttl,
    )?;
    let expires_at = Utc::now() + config.refresh_token_ttl;
    auth_repo::store_refresh_token(db, &user.id, &sha256_hex(&refresh_token), expires_at).await?;
    Ok(Session {
        user,
        access_token,
        refresh_token,
    })
}

pub async fn request_code(state: &AppState, email: Option<String>) -> AppResult<()> {
    let email = require_valid_email(email)?;
    let user = users::find_or_create_by_email(&state.db, &email).await?;
    send_new_code(state, &user).await
}

pub async fn register(state: &AppState, body: RegisterBody) -> AppResult<()> {
    let email = require_valid_email(body.email)?;
    let name = super::required_text(body.name, "Name")?;
    let birth_date = body.birth_date.unwrap_or_default().trim().to_string();
    if NaiveDate::parse_from_str(&birth_date, "%Y-%m-%d")
        .map(|d| d.format("%Y-%m-%d").to_string() != birth_date)
        .unwrap_or(true)
    {
        return Err(AppError::bad_request(
            "birthDate must use YYYY-MM-DD format",
        ));
    }

    let profile = users::Profile {
        name: &name,
        birth_date: &birth_date,
    };
    let user = users::upsert_profile_by_email(&state.db, &email, profile).await?;
    send_new_code(state, &user).await
}

pub async fn verify_code(
    state: &AppState,
    email: Option<String>,
    code: Option<String>,
) -> AppResult<Session> {
    let email = normalize_email(&email.unwrap_or_default());
    let code = code.unwrap_or_default().trim().to_string();
    if email.is_empty() || code.is_empty() {
        return Err(AppError::bad_request("Email and code are required"));
    }

    let mut tx = state.db.begin().await?;
    let login_code = auth_repo::latest_active_login_code(&mut *tx, &email)
        .await?
        .filter(|stored| constant_time_eq(&stored.code_hash, &sha256_hex(&code)));
    let Some(login_code) = login_code else {
        tracing::warn!(%email, "sign-in failed: invalid or expired code");
        return Err(AppError::unauthorized("Invalid or expired code"));
    };

    auth_repo::consume_login_code(&mut *tx, &login_code.id).await?;
    users::mark_email_verified(&mut *tx, &login_code.user_id).await?;
    let user = users::get_by_id(&mut *tx, &login_code.user_id)
        .await?
        .ok_or_else(|| AppError::not_found("User not found"))?;
    let session = issue_session(state, &mut *tx, user).await?;
    tx.commit().await?;
    Ok(session)
}

pub async fn refresh(state: &AppState, refresh_token: Option<String>) -> AppResult<Session> {
    let token = refresh_token.unwrap_or_default().trim().to_string();
    if token.is_empty() {
        return Err(AppError::bad_request("refreshToken is required"));
    }

    let identity = verify_token(&token, &state.config.jwt_refresh_secret, TokenType::Refresh)?;
    let invalid = || AppError::unauthorized("Invalid or expired refresh token");
    let stored = auth_repo::find_refresh_token(&state.db, &sha256_hex(&token))
        .await?
        .ok_or_else(invalid)?;
    if stored.user_id != identity.user_id || stored.expires_at <= Utc::now() {
        return Err(invalid());
    }

    let user = users::get_by_id(&state.db, &identity.user_id)
        .await?
        .ok_or_else(|| AppError::not_found("User not found"))?;

    let mut tx = state.db.begin().await?;
    // Revoked tokens are refused here, except a rotated one whose successor may not have reached
    // the client (see REFRESH_ROTATION_GRACE and `rotate_refresh_token`).
    let Some(previous) =
        auth_repo::rotate_refresh_token(&mut *tx, &stored.id, REFRESH_ROTATION_GRACE).await?
    else {
        return Err(invalid());
    };
    let session = issue_session(state, &mut *tx, user).await?;
    auth_repo::replace_refresh_token(
        &mut tx,
        &stored.id,
        &sha256_hex(&session.refresh_token),
        previous.as_deref(),
        REFRESH_ROTATION_GRACE,
    )
    .await?;
    tx.commit().await?;
    Ok(session)
}

/// Revokes the refresh token if one is given. Never fails on a bad token: the goal is to end up
/// signed out either way.
pub async fn logout(state: &AppState, refresh_token: Option<String>) -> AppResult<()> {
    let token = refresh_token.unwrap_or_default().trim().to_string();
    if !token.is_empty() {
        auth_repo::revoke_refresh_token_by_hash(&state.db, &sha256_hex(&token)).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_emails_like_the_old_regex() {
        for ok in ["a@b.co", "first.last@mail.example.com", "x@y.z"] {
            assert!(is_valid_email(ok), "{ok}");
        }
        for bad in [
            "", "a@b", "a@.com.", "@b.co", "a@b.", "a b@c.de", "a@@b.co", "a@b@c.de", "a@.b",
        ] {
            assert!(!is_valid_email(bad), "{bad}");
        }
    }
}
