//! Login codes and refresh tokens. Both are stored as SHA-256 hashes, never in clear.

use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgExecutor, PgPool};

use crate::error::AppResult;

#[derive(Debug, FromRow)]
pub struct LoginCode {
    pub id: String,
    pub user_id: String,
    pub code_hash: String,
}

#[derive(Debug, FromRow)]
pub struct RefreshToken {
    pub id: String,
    pub user_id: String,
    pub expires_at: DateTime<Utc>,
}

/// Stores a new login code and clears out expired ones.
pub async fn store_login_code(
    db: &PgPool,
    user_id: &str,
    email: &str,
    code_hash: &str,
    expires_at: DateTime<Utc>,
) -> AppResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM login_codes WHERE expires_at < NOW()")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO login_codes (user_id, email, code_hash, expires_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(email)
    .bind(code_hash)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// The newest unused, unexpired code for `email`, locked until the transaction ends.
pub async fn latest_active_login_code(
    db: impl PgExecutor<'_>,
    email: &str,
) -> AppResult<Option<LoginCode>> {
    Ok(sqlx::query_as(
        "SELECT id::text AS id, user_id, code_hash
         FROM login_codes
         WHERE email = $1 AND consumed_at IS NULL AND expires_at > NOW()
         ORDER BY created_at DESC
         LIMIT 1
         FOR UPDATE",
    )
    .bind(email)
    .fetch_optional(db)
    .await?)
}

pub async fn consume_login_code(db: impl PgExecutor<'_>, id: &str) -> AppResult<()> {
    sqlx::query("UPDATE login_codes SET consumed_at = NOW() WHERE id = $1::uuid")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn store_refresh_token(
    db: impl PgExecutor<'_>,
    user_id: &str,
    token_hash: &str,
    expires_at: DateTime<Utc>,
) -> AppResult<()> {
    sqlx::query("INSERT INTO refresh_tokens (user_id, token_hash, expires_at) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(token_hash)
        .bind(expires_at)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn find_refresh_token(
    db: impl PgExecutor<'_>,
    token_hash: &str,
) -> AppResult<Option<RefreshToken>> {
    Ok(sqlx::query_as(
        "SELECT id::text AS id, user_id, expires_at FROM refresh_tokens WHERE token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await?)
}

/// Retires a token because it is being exchanged for a new one. Returns `false` if it may not be
/// exchanged: revoked by a logout, or rotated more than `grace` ago. A token rotated within
/// `grace` can be exchanged again, so concurrent refreshes with the same token all succeed. The
/// check and the update are one statement, so a refresh racing a logout can't slip through.
pub async fn rotate_refresh_token(
    db: impl PgExecutor<'_>,
    id: &str,
    grace: Duration,
) -> AppResult<bool> {
    let result = sqlx::query(
        "UPDATE refresh_tokens
         SET revoked_at = COALESCE(revoked_at, NOW()), rotated_at = COALESCE(rotated_at, NOW())
         WHERE id = $1::uuid
           AND (revoked_at IS NULL OR rotated_at > NOW() - make_interval(secs => $2))",
    )
    .bind(id)
    .bind(grace.as_secs_f64())
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Revokes a token at logout. Also ends the rotation grace of the same user's recently rotated
/// tokens, so a token replaced moments before the logout can't start a new session.
pub async fn revoke_refresh_token_by_hash(
    db: impl PgExecutor<'_>,
    token_hash: &str,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE refresh_tokens
         SET revoked_at = COALESCE(revoked_at, NOW()), rotated_at = NULL
         WHERE token_hash = $1
            OR (rotated_at IS NOT NULL
                AND user_id = (SELECT user_id FROM refresh_tokens WHERE token_hash = $1))",
    )
    .bind(token_hash)
    .execute(db)
    .await?;
    Ok(())
}
