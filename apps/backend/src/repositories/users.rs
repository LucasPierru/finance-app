use sqlx::{FromRow, PgExecutor};

use crate::error::AppResult;
use crate::models::User;

const USER_COLUMNS: &str = "id, email, name, TO_CHAR(birth_date, 'YYYY-MM-DD') AS birth_date, \
                            onboarding_finished_at IS NOT NULL AS onboarding_finished";

#[derive(FromRow)]
struct UserRow {
    id: String,
    email: Option<String>,
    name: Option<String>,
    birth_date: Option<String>,
    onboarding_finished: bool,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            email: row.email.unwrap_or_default(),
            name: super::non_empty(row.name),
            birth_date: row.birth_date,
            onboarding_finished: row.onboarding_finished,
        }
    }
}

pub async fn get_by_id(db: impl PgExecutor<'_>, user_id: &str) -> AppResult<Option<User>> {
    let row: Option<UserRow> =
        sqlx::query_as(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = $1"))
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    Ok(row.map(User::from))
}

/// `email` must already be normalized (trimmed, lower-case).
pub async fn find_or_create_by_email(db: impl PgExecutor<'_>, email: &str) -> AppResult<User> {
    // The no-op update makes RETURNING give back the existing row on conflict.
    let row: UserRow = sqlx::query_as(&format!(
        "INSERT INTO users (id, email, created_at, updated_at)
         VALUES ($1, $2, NOW(), NOW())
         ON CONFLICT (email) WHERE email IS NOT NULL DO UPDATE SET email = EXCLUDED.email
         RETURNING {USER_COLUMNS}"
    ))
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(email)
    .fetch_one(db)
    .await?;
    Ok(row.into())
}

/// Records that the user finished the first-run setup, or reopens it.
pub async fn set_onboarding_finished(
    db: impl PgExecutor<'_>,
    user_id: &str,
    finished: bool,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE users SET onboarding_finished_at = CASE WHEN $2 THEN COALESCE(onboarding_finished_at, NOW()) END,
                          updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(finished)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn mark_email_verified(db: impl PgExecutor<'_>, user_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE users SET email_verified_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub struct Profile<'a> {
    pub name: &'a str,
    /// `YYYY-MM-DD`
    pub birth_date: &'a str,
}

/// Creates the user with this profile, or fills in the profile of an existing user who has none
/// yet (they signed in before registering). An existing profile is never overwritten: registering
/// happens before the email is verified, so it must not let anyone change someone else's details.
pub async fn upsert_profile_by_email(
    db: impl PgExecutor<'_>,
    email: &str,
    profile: Profile<'_>,
) -> AppResult<User> {
    let row: UserRow = sqlx::query_as(&format!(
        "INSERT INTO users (id, email, name, birth_date, created_at, updated_at)
         VALUES ($1, $2, $3, $4::date, NOW(), NOW())
         ON CONFLICT (email) WHERE email IS NOT NULL DO UPDATE SET
           name = COALESCE(users.name, EXCLUDED.name),
           birth_date = COALESCE(users.birth_date, EXCLUDED.birth_date),
           updated_at = NOW()
         RETURNING {USER_COLUMNS}"
    ))
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(email)
    .bind(profile.name)
    .bind(profile.birth_date)
    .fetch_one(db)
    .await?;
    Ok(row.into())
}
