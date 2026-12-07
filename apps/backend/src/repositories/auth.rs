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

/// Retires a token because it is being exchanged for a new one. Returns `None` if it may not be
/// exchanged: revoked by a logout, or rotated more than `grace` ago and its successor already used.
///
/// A rotated token stays exchangeable
/// - for `grace` after its rotation, so concurrent refreshes with the same token all succeed;
/// - after that, as long as its successor was never used: the response carrying the successor
///   probably never reached the client, which still holds this token.
///
/// On success, returns the successor this exchange makes obsolete, if any (see
/// [`replace_refresh_token`]). The check and the update are one statement, so a refresh racing a
/// logout can't slip through.
pub async fn rotate_refresh_token(
    db: impl PgExecutor<'_>,
    id: &str,
    grace: Duration,
) -> AppResult<Option<Option<String>>> {
    let row: Option<(Option<String>,)> = sqlx::query_as(
        "UPDATE refresh_tokens t
         SET revoked_at = COALESCE(t.revoked_at, NOW()), rotated_at = COALESCE(t.rotated_at, NOW())
         WHERE t.id = $1::uuid
           AND (t.revoked_at IS NULL
                OR (t.rotated_at IS NOT NULL
                    AND (t.rotated_at > NOW() - make_interval(secs => $2)
                         OR EXISTS (SELECT 1 FROM refresh_tokens s
                                    WHERE s.id = t.replaced_by AND s.revoked_at IS NULL))))
         RETURNING t.replaced_by::text",
    )
    .bind(id)
    .bind(grace.as_secs_f64())
    .fetch_optional(db)
    .await?;
    Ok(row.map(|(previous,)| previous))
}

/// Records `new_token_hash` as the successor of token `id`. `previous` (from
/// [`rotate_refresh_token`]) was an earlier successor the client apparently never received: it is
/// revoked, unless it is younger than `grace` (another request racing this one may have handed
/// it to the client).
pub async fn replace_refresh_token(
    db: &mut sqlx::PgConnection,
    id: &str,
    new_token_hash: &str,
    previous: Option<&str>,
    grace: Duration,
) -> AppResult<()> {
    if let Some(previous) = previous {
        sqlx::query(
            "UPDATE refresh_tokens SET revoked_at = NOW()
             WHERE id = $1::uuid AND revoked_at IS NULL
               AND created_at <= NOW() - make_interval(secs => $2)",
        )
        .bind(previous)
        .bind(grace.as_secs_f64())
        .execute(&mut *db)
        .await?;
    }
    sqlx::query(
        "UPDATE refresh_tokens
         SET replaced_by = (SELECT id FROM refresh_tokens WHERE token_hash = $2)
         WHERE id = $1::uuid",
    )
    .bind(id)
    .bind(new_token_hash)
    .execute(&mut *db)
    .await?;
    Ok(())
}

/// Revokes a token at logout. Also clears `rotated_at` on the same user's rotated tokens, which
/// makes them unexchangeable (see [`rotate_refresh_token`]): a token replaced before the logout
/// can't start a new session.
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
