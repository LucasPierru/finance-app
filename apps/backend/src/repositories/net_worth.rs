//! Net worth: bank balances (today and their daily history) and manual assets and debts.

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgPool};

use super::to_iso;
use crate::error::{AppError, AppResult};
use crate::models::{ManualAsset, NetWorthAccount, NetWorthPoint};

/// Plaid account types that are owed rather than owned.
const DEBT_TYPES: &str = "('credit', 'loan')";

#[derive(FromRow)]
struct AccountRow {
    account_id: String,
    name: String,
    institution_name: Option<String>,
    mask: Option<String>,
    kind: String,
    subtype: Option<String>,
    balance: f64,
    is_debt: bool,
    iso_currency_code: Option<String>,
    synced_at: Option<DateTime<Utc>>,
}

/// The user's bank accounts with a known balance.
pub async fn accounts(db: &PgPool, user_id: &str) -> AppResult<Vec<NetWorthAccount>> {
    let rows: Vec<AccountRow> = sqlx::query_as(&format!(
        "SELECT a.account_id, a.name, i.institution_name, a.mask, a.type AS kind, a.subtype,
                a.current_balance::float8 AS balance, a.type IN {DEBT_TYPES} AS is_debt,
                a.iso_currency_code, i.last_sync_at AS synced_at
         FROM plaid_accounts a
         JOIN plaid_items i ON i.item_id = a.item_id
         WHERE a.user_id = $1 AND a.current_balance IS NOT NULL
         ORDER BY is_debt, a.current_balance DESC"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| NetWorthAccount {
            account_id: r.account_id,
            name: r.name,
            institution_name: r.institution_name,
            mask: r.mask,
            kind: r.kind,
            subtype: r.subtype,
            balance: r.balance,
            is_debt: r.is_debt,
            iso_currency_code: r.iso_currency_code,
            synced_at: r.synced_at.map(to_iso),
        })
        .collect())
}

#[derive(FromRow)]
struct ManualRow {
    id: String,
    name: String,
    is_debt: bool,
    value: f64,
    value_date: String,
}

impl From<ManualRow> for ManualAsset {
    fn from(r: ManualRow) -> Self {
        Self {
            id: r.id,
            name: r.name,
            is_debt: r.is_debt,
            value: r.value,
            value_date: r.value_date,
        }
    }
}

const MANUAL_COLUMNS: &str =
    "id, name, is_debt, value::float8 AS value, TO_CHAR(value_date, 'YYYY-MM-DD') AS value_date";

pub async fn list_manual(db: &PgPool, user_id: &str) -> AppResult<Vec<ManualAsset>> {
    let rows: Vec<ManualRow> = sqlx::query_as(&format!(
        "SELECT {MANUAL_COLUMNS} FROM manual_assets WHERE user_id = $1 ORDER BY is_debt, value DESC"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub struct ManualInput<'a> {
    pub name: &'a str,
    pub is_debt: bool,
    pub value: f64,
    pub value_date: NaiveDate,
}

pub async fn create_manual(
    db: &PgPool,
    user_id: &str,
    input: ManualInput<'_>,
) -> AppResult<ManualAsset> {
    let row: ManualRow = sqlx::query_as(&format!(
        "INSERT INTO manual_assets (id, user_id, name, is_debt, value, value_date)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING {MANUAL_COLUMNS}"
    ))
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(user_id)
    .bind(input.name)
    .bind(input.is_debt)
    .bind(input.value)
    .bind(input.value_date)
    .fetch_one(db)
    .await?;
    Ok(row.into())
}

pub async fn update_manual(
    db: &PgPool,
    user_id: &str,
    id: &str,
    input: ManualInput<'_>,
) -> AppResult<ManualAsset> {
    let row: Option<ManualRow> = sqlx::query_as(&format!(
        "UPDATE manual_assets
         SET name = $3, is_debt = $4, value = $5, value_date = $6, updated_at = NOW()
         WHERE id = $1 AND user_id = $2
         RETURNING {MANUAL_COLUMNS}"
    ))
    .bind(id)
    .bind(user_id)
    .bind(input.name)
    .bind(input.is_debt)
    .bind(input.value)
    .bind(input.value_date)
    .fetch_optional(db)
    .await?;
    row.map(Into::into)
        .ok_or_else(|| AppError::not_found("Asset not found"))
}

pub async fn delete_manual(db: &PgPool, user_id: &str, id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM manual_assets WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Asset not found"));
    }
    Ok(())
}

#[derive(FromRow)]
struct PointRow {
    date: String,
    assets: f64,
    debts: f64,
}

/// Net worth for each day from `from` (or the first day with data, if later) to today. Each
/// account counts its latest balance on or before the day; each manual item counts from its date.
pub async fn history(db: &PgPool, user_id: &str, from: NaiveDate) -> AppResult<Vec<NetWorthPoint>> {
    let rows: Vec<PointRow> = sqlx::query_as(&format!(
        "WITH first_day AS (
           SELECT LEAST(
             (SELECT MIN(day) FROM account_balances WHERE user_id = $1),
             (SELECT MIN(value_date) FROM manual_assets WHERE user_id = $1)
           ) AS day
         ),
         days AS (
           SELECT generate_series(GREATEST($2::date, (SELECT day FROM first_day)), CURRENT_DATE, interval '1 day')::date AS day
           WHERE (SELECT day FROM first_day) IS NOT NULL
         ),
         accounts AS (
           SELECT account_id, type IN {DEBT_TYPES} AS is_debt FROM plaid_accounts WHERE user_id = $1
         ),
         balances AS (
           SELECT d.day, a.is_debt,
                  (SELECT b.balance FROM account_balances b
                   WHERE b.account_id = a.account_id AND b.day <= d.day
                   ORDER BY b.day DESC LIMIT 1) AS balance
           FROM days d CROSS JOIN accounts a
         ),
         bank AS (
           SELECT day,
                  COALESCE(SUM(balance) FILTER (WHERE NOT is_debt), 0) AS assets,
                  COALESCE(SUM(balance) FILTER (WHERE is_debt), 0) AS debts
           FROM balances GROUP BY day
         ),
         manual AS (
           SELECT d.day,
                  COALESCE(SUM(m.value) FILTER (WHERE NOT m.is_debt), 0) AS assets,
                  COALESCE(SUM(m.value) FILTER (WHERE m.is_debt), 0) AS debts
           FROM days d LEFT JOIN manual_assets m ON m.user_id = $1 AND m.value_date <= d.day
           GROUP BY d.day
         )
         SELECT TO_CHAR(d.day, 'YYYY-MM-DD') AS date,
                (COALESCE(bank.assets, 0) + COALESCE(manual.assets, 0))::float8 AS assets,
                (COALESCE(bank.debts, 0) + COALESCE(manual.debts, 0))::float8 AS debts
         FROM days d
         LEFT JOIN bank ON bank.day = d.day
         LEFT JOIN manual ON manual.day = d.day
         ORDER BY d.day"
    ))
    .bind(user_id)
    .bind(from)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| NetWorthPoint {
            date: r.date,
            total: r.assets - r.debts,
            assets: r.assets,
            debts: r.debts,
        })
        .collect())
}
