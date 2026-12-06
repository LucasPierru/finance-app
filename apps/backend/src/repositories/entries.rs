//! Recurring income and expenses ("revenues" and "costs"). They live in the `transactions`
//! table as rows with `source = 'manual'` and a non-null `frequency`.

use sqlx::{FromRow, PgExecutor, PgPool};

use crate::error::AppResult;
use crate::models::{FinanceEntry, FinanceEntryType, FinanceFrequency, FinanceItem};

/// An entry whose category has been resolved to an existing category.
#[derive(Debug, Clone)]
pub struct ResolvedEntry {
    pub id: Option<String>,
    pub name: String,
    pub category_id: String,
    pub amount: f64,
    pub raw_amount: String,
    pub frequency: FinanceFrequency,
}

#[derive(FromRow)]
struct EntryRow {
    id: String,
    flow: String,
    name: String,
    category_id: String,
    category_name: String,
    amount: f64,
    raw_amount: Option<String>,
    frequency: String,
}

impl EntryRow {
    fn into_entry(self) -> AppResult<FinanceEntry> {
        Ok(FinanceEntry {
            kind: FinanceEntryType::from_db(&self.flow)?,
            item: FinanceItem {
                id: self.id,
                name: self.name,
                category_id: self.category_id,
                category_name: self.category_name,
                amount: self.amount,
                raw_amount: self.raw_amount.unwrap_or_default(),
                frequency: FinanceFrequency::from_db(&self.frequency)?,
            },
        })
    }
}

pub async fn list(
    db: &PgPool,
    user_id: &str,
    kind: Option<FinanceEntryType>,
) -> AppResult<Vec<FinanceEntry>> {
    let rows: Vec<EntryRow> = sqlx::query_as(
        "SELECT e.id, e.flow, e.name, e.category_id, c.name AS category_name,
                e.amount::float8 AS amount, e.raw_amount, e.frequency
         FROM transactions e
         JOIN categories c ON c.id = e.category_id
         WHERE e.user_id = $1 AND e.source = 'manual' AND e.frequency IS NOT NULL
           AND ($2::text IS NULL OR e.flow = $2)
         ORDER BY e.created_at ASC",
    )
    .bind(user_id)
    .bind(kind.map(FinanceEntryType::as_str))
    .fetch_all(db)
    .await?;
    rows.into_iter().map(EntryRow::into_entry).collect()
}

pub async fn insert(
    db: impl PgExecutor<'_>,
    user_id: &str,
    kind: FinanceEntryType,
    entry: &ResolvedEntry,
) -> AppResult<FinanceItem> {
    let id = entry
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_string);

    let row: EntryRow = sqlx::query_as(
        "WITH ins AS (
           INSERT INTO transactions (id, user_id, source, flow, name, category_id, amount, raw_amount, frequency, date)
           VALUES ($1, $2, 'manual', $3, $4, $5, $6, $7, $8, CURRENT_DATE)
           RETURNING id, flow, name, category_id, amount, raw_amount, frequency
         )
         SELECT ins.id, ins.flow, ins.name, ins.category_id, c.name AS category_name,
                ins.amount::float8 AS amount, ins.raw_amount, ins.frequency
         FROM ins JOIN categories c ON c.id = ins.category_id",
    )
    .bind(id)
    .bind(user_id)
    .bind(kind.as_str())
    .bind(&entry.name)
    .bind(&entry.category_id)
    .bind(entry.amount)
    .bind(&entry.raw_amount)
    .bind(entry.frequency.as_str())
    .fetch_one(db)
    .await?;
    Ok(row.into_entry()?.item)
}

/// Replaces all of a user's recurring entries of one type, atomically.
pub async fn replace_all(
    db: &PgPool,
    user_id: &str,
    kind: FinanceEntryType,
    entries: &[ResolvedEntry],
) -> AppResult<Vec<FinanceItem>> {
    let mut tx = db.begin().await?;
    sqlx::query(
        "DELETE FROM transactions WHERE user_id = $1 AND source = 'manual' AND flow = $2 AND frequency IS NOT NULL",
    )
    .bind(user_id)
    .bind(kind.as_str())
    .execute(&mut *tx)
    .await?;

    let mut saved = Vec::with_capacity(entries.len());
    for entry in entries {
        saved.push(insert(&mut *tx, user_id, kind, entry).await?);
    }
    tx.commit().await?;
    Ok(saved)
}
