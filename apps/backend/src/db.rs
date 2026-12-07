//! Database migrations.
//!
//! The SQL files in `migrations/` are numbered and embedded in the binary at compile time. Each
//! one runs once per database, in order; sqlx records them in `_sqlx_migrations` (with a checksum,
//! so editing a migration that has already run is an error: add a new one instead).
//!
//! Databases created before migrations were tracked (from the old `sql/schema.sql` plus
//! `sql/migration-NNN-*.sql` files, up to 010) are adopted: migration 0001 (the baseline, which is
//! that same schema) is recorded as applied without running it, then the later ones run normally.

use anyhow::{bail, Context};
use sqlx::migrate::{Migrate, Migrator};
use sqlx::PgPool;

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// Version of `migrations/0001_baseline.sql`.
const BASELINE_VERSION: i64 = 1;

/// Arbitrary key for the advisory lock that serializes adoption between instances starting at once.
const ADOPTION_LOCK_KEY: i64 = 0x7275_6e77_6179;

/// Applies every pending migration. Safe to call from several processes at once.
pub async fn migrate(db: &PgPool) -> anyhow::Result<()> {
    adopt_untracked_database(db).await?;
    MIGRATOR
        .run(db)
        .await
        .context("could not apply the database migrations")?;
    Ok(())
}

/// Records the baseline as applied on a database that already has the schema but no migration
/// history. Does nothing on an empty database or one whose migrations are already tracked.
async fn adopt_untracked_database(db: &PgPool) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ADOPTION_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    let (tracked, has_schema): (bool, bool) = sqlx::query_as(
        "SELECT to_regclass('public._sqlx_migrations') IS NOT NULL,
                to_regclass('public.users') IS NOT NULL",
    )
    .fetch_one(&mut *tx)
    .await?;
    if tracked || !has_schema {
        return Ok(());
    }

    // The baseline is the schema after the old migration 010, which added `budget_plan_items.kind`.
    let (up_to_date,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'public' AND table_name = 'budget_plan_items'
                          AND column_name = 'kind')",
    )
    .fetch_one(&mut *tx)
    .await?;
    if !up_to_date {
        bail!(
            "this database was created before migrations were tracked and is missing old \
             migrations: apply the sql/migration-NNN-*.sql files up to 010 from git history \
             (before 2026-12-06), or reset it with `npm run db:reset`"
        );
    }

    let Some(baseline) = MIGRATOR
        .iter()
        .find(|migration| migration.version == BASELINE_VERSION)
    else {
        bail!("migration {BASELINE_VERSION} (the baseline) is missing");
    };
    tx.ensure_migrations_table().await?;
    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
         VALUES ($1, $2, TRUE, $3, 0)",
    )
    .bind(baseline.version)
    .bind(baseline.description.as_ref())
    .bind(baseline.checksum.as_ref())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!("adopted an existing database at the baseline migration");
    Ok(())
}
