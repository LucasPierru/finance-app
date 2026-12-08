//! Rules saved by "Also change similar transactions": a merchant and what to give its future
//! transactions. Rules are applied once, to transactions as they first arrive from the bank.

use sqlx::{FromRow, PgPool};

use super::transactions::{TransactionOverride, FUZZY_SIMILARITY_THRESHOLD};
use crate::error::{AppError, AppResult};
use crate::models::{CategoryRule, FinanceEntryType};

#[derive(FromRow)]
struct RuleRow {
    id: String,
    merchant: String,
    category_id: Option<String>,
    category_name: Option<String>,
    sub_category_id: Option<String>,
    sub_category_name: Option<String>,
    flow: Option<String>,
    is_internal: Option<bool>,
}

impl RuleRow {
    fn into_model(self) -> AppResult<CategoryRule> {
        Ok(CategoryRule {
            id: self.id,
            merchant: self.merchant,
            category_id: self.category_id,
            category_name: self.category_name,
            sub_category_id: self.sub_category_id,
            sub_category_name: self.sub_category_name,
            flow: self
                .flow
                .as_deref()
                .map(FinanceEntryType::from_db)
                .transpose()?,
            is_internal: self.is_internal,
        })
    }
}

/// Saves (or replaces) the rule for the merchant of `transaction_id`.
pub async fn save_from_transaction(
    db: &PgPool,
    user_id: &str,
    transaction_id: &str,
    change: &TransactionOverride,
) -> AppResult<()> {
    let result = sqlx::query(
        "INSERT INTO category_rules (user_id, merchant, category_id, sub_category_id, flow, is_internal)
         SELECT t.user_id, COALESCE(NULLIF(t.merchant_name, ''), t.name), $3, $4, $5, $6
         FROM transactions t WHERE t.id = $1 AND t.user_id = $2
         ON CONFLICT (user_id, LOWER(merchant)) DO UPDATE SET
           merchant = EXCLUDED.merchant,
           category_id = EXCLUDED.category_id,
           sub_category_id = EXCLUDED.sub_category_id,
           flow = EXCLUDED.flow,
           is_internal = EXCLUDED.is_internal,
           updated_at = NOW()",
    )
    .bind(transaction_id)
    .bind(user_id)
    .bind(&change.category_id)
    .bind(&change.sub_category_id)
    .bind(change.flow.map(FinanceEntryType::as_str))
    .bind(change.is_internal)
    .execute(db)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Transaction not found"));
    }
    Ok(())
}

pub async fn list(db: &PgPool, user_id: &str) -> AppResult<Vec<CategoryRule>> {
    let rows: Vec<RuleRow> = sqlx::query_as(
        "SELECT r.id, r.merchant, r.category_id, c.name AS category_name,
                r.sub_category_id, sc.name AS sub_category_name, r.flow, r.is_internal
         FROM category_rules r
         LEFT JOIN categories c ON c.id = r.category_id
         LEFT JOIN subcategories sc ON sc.id = r.sub_category_id
         WHERE r.user_id = $1
         ORDER BY LOWER(r.merchant)",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    rows.into_iter().map(RuleRow::into_model).collect()
}

pub async fn delete(db: &PgPool, user_id: &str, id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM category_rules WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Rule not found"));
    }
    Ok(())
}

/// Applies the user's rules to newly arrived transactions: each gets the rule whose merchant is
/// most similar to its own, if any is similar enough.
pub async fn apply_to_new(db: &PgPool, user_id: &str, transaction_ids: &[String]) -> AppResult<()> {
    if transaction_ids.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "WITH matched AS (
           SELECT t.id AS transaction_id, r.category_id, r.sub_category_id, r.flow, r.is_internal
           FROM transactions t
           CROSS JOIN LATERAL (
             SELECT r.category_id, r.sub_category_id, r.flow, r.is_internal
             FROM category_rules r
             WHERE r.user_id = t.user_id
               AND similarity(LOWER(r.merchant), LOWER(COALESCE(NULLIF(t.merchant_name, ''), t.name))) >= $3
             ORDER BY similarity(LOWER(r.merchant), LOWER(COALESCE(NULLIF(t.merchant_name, ''), t.name))) DESC,
                      r.updated_at DESC
             LIMIT 1
           ) r
           WHERE t.user_id = $1 AND t.id = ANY($2)
         )
         UPDATE transactions t
         SET category_id = m.category_id,
             sub_category_id = m.sub_category_id,
             flow = COALESCE(m.flow, t.flow),
             is_internal = COALESCE(m.is_internal, t.is_internal),
             updated_at = NOW()
         FROM matched m
         WHERE t.id = m.transaction_id AND t.user_id = $1",
    )
    .bind(user_id)
    .bind(transaction_ids)
    .bind(FUZZY_SIMILARITY_THRESHOLD)
    .execute(db)
    .await?;
    Ok(())
}
