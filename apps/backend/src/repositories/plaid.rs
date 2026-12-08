//! Connected banks (Plaid "items"), their accounts, and the transactions synced from them.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

use super::transactions::{into_models, TransactionRow, TX_COLUMNS, TX_JOINS};
use super::{non_empty, to_iso};
use crate::crypto::decrypt_plaid_token;
use crate::error::AppResult;
use crate::models::{BankAccount, BankConnectionState, BankTransaction, PlaidConnection};

/// A connected bank, with its access token already decrypted.
pub struct StoredItem {
    pub item_id: String,
    pub access_token: String,
    pub institution_name: Option<String>,
    pub cursor: Option<String>,
}

/// Everything learned from one sync of one bank, ready to be saved.
pub struct ItemSnapshot<'a> {
    pub item_id: &'a str,
    pub encrypted_access_token: String,
    pub institution_name: Option<&'a str>,
    pub cursor: Option<&'a str>,
    /// The item's current accounts; accounts not in this list are removed.
    pub accounts: &'a [BankAccount],
    /// Transactions to insert or update.
    pub transactions: &'a [BankTransaction],
    /// Transactions Plaid reported as removed.
    pub removed_transaction_ids: &'a [String],
    /// When true, `transactions` is the complete list for this item: delete any others.
    pub prune_missing_transactions: bool,
}

#[derive(FromRow)]
struct ItemRow {
    item_id: String,
    access_token: String,
    institution_name: Option<String>,
    cursor: Option<String>,
}

#[derive(FromRow)]
struct ConnectionRow {
    item_id: String,
    institution_name: Option<String>,
    last_sync_at: Option<DateTime<Utc>>,
    login_required: bool,
}

#[derive(FromRow)]
struct AccountRow {
    account_id: String,
    item_id: String,
    name: String,
    official_name: Option<String>,
    mask: Option<String>,
    kind: String,
    subtype: Option<String>,
    current_balance: Option<f64>,
    available_balance: Option<f64>,
    iso_currency_code: Option<String>,
}

impl AccountRow {
    fn into_model(self) -> BankAccount {
        BankAccount {
            account_id: self.account_id,
            name: self.name,
            official_name: non_empty(self.official_name),
            mask: non_empty(self.mask),
            kind: self.kind,
            subtype: non_empty(self.subtype),
            current_balance: self.current_balance,
            available_balance: self.available_balance,
            iso_currency_code: non_empty(self.iso_currency_code),
        }
    }
}

pub async fn list_items(
    db: &PgPool,
    user_id: &str,
    encryption_secret: &str,
) -> AppResult<Vec<StoredItem>> {
    let rows: Vec<ItemRow> =
        sqlx::query_as("SELECT item_id, access_token, institution_name, cursor FROM plaid_items WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(db)
            .await?;

    rows.into_iter()
        .map(|row| {
            Ok(StoredItem {
                access_token: decrypt_plaid_token(&row.access_token, encryption_secret)?,
                item_id: row.item_id,
                institution_name: non_empty(row.institution_name),
                cursor: non_empty(row.cursor),
            })
        })
        .collect()
}

/// Marks a bank as needing the user to sign in again (Plaid ITEM_LOGIN_REQUIRED).
pub async fn set_login_required(db: &PgPool, user_id: &str, item_id: &str) -> AppResult<()> {
    sqlx::query("UPDATE plaid_items SET login_required = TRUE WHERE item_id = $1 AND user_id = $2")
        .bind(item_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn connection_state(db: &PgPool, user_id: &str) -> AppResult<BankConnectionState> {
    let items: Vec<ConnectionRow> = sqlx::query_as(
        "SELECT item_id, institution_name, last_sync_at, login_required FROM plaid_items
         WHERE user_id = $1 ORDER BY last_sync_at DESC NULLS LAST",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;

    if items.is_empty() {
        return Ok(BankConnectionState {
            connected: false,
            connections: Vec::new(),
            institution_name: None,
            last_sync_at: None,
            accounts: Vec::new(),
            recent_transactions: Vec::new(),
            sync_errors: None,
        });
    }

    let item_ids: Vec<&str> = items.iter().map(|i| i.item_id.as_str()).collect();
    let recent_sql = format!(
        "SELECT {TX_COLUMNS} FROM transactions t {TX_JOINS}
         WHERE t.user_id = $1 AND (t.source = 'plaid' OR (t.source = 'manual' AND t.frequency IS NULL))
         ORDER BY t.date DESC, t.id DESC
         LIMIT 200"
    );
    let (account_rows, transaction_rows) = tokio::try_join!(
        sqlx::query_as::<_, AccountRow>(
            "SELECT account_id, item_id, name, official_name, mask, type AS kind, subtype,
                    current_balance::float8 AS current_balance, available_balance::float8 AS available_balance,
                    iso_currency_code
             FROM plaid_accounts WHERE item_id = ANY($1) ORDER BY name ASC",
        )
        .bind(&item_ids)
        .fetch_all(db),
        sqlx::query_as::<_, TransactionRow>(&recent_sql)
        .bind(user_id)
        .fetch_all(db),
    )?;

    let mut accounts = Vec::with_capacity(account_rows.len());
    let mut accounts_by_item: HashMap<String, Vec<BankAccount>> = HashMap::new();
    for row in account_rows {
        let item_id = row.item_id.clone();
        let account = row.into_model();
        accounts_by_item
            .entry(item_id)
            .or_default()
            .push(account.clone());
        accounts.push(account);
    }

    let last_sync_at = items
        .iter()
        .filter_map(|i| i.last_sync_at)
        .max()
        .map(to_iso);
    let connections: Vec<PlaidConnection> = items
        .into_iter()
        .map(|item| PlaidConnection {
            accounts: accounts_by_item.remove(&item.item_id).unwrap_or_default(),
            item_id: item.item_id,
            institution_name: non_empty(item.institution_name),
            last_sync_at: item.last_sync_at.map(to_iso),
            login_required: item.login_required,
        })
        .collect();

    Ok(BankConnectionState {
        connected: true,
        institution_name: connections.first().and_then(|c| c.institution_name.clone()),
        connections,
        last_sync_at,
        accounts,
        recent_transactions: into_models(transaction_rows)?,
        sync_errors: None,
    })
}

/// Saves one bank's sync result in a single database transaction, then auto-categorizes.
pub async fn save_snapshot(
    db: &PgPool,
    user_id: &str,
    snapshot: &ItemSnapshot<'_>,
) -> AppResult<()> {
    let mut tx = db.begin().await?;

    sqlx::query(
        "INSERT INTO plaid_items (item_id, user_id, access_token, institution_name, cursor, last_sync_at)
         VALUES ($1, $2, $3, $4, $5, NOW())
         ON CONFLICT (item_id) DO UPDATE SET
           access_token = EXCLUDED.access_token,
           institution_name = EXCLUDED.institution_name,
           cursor = EXCLUDED.cursor,
           last_sync_at = EXCLUDED.last_sync_at,
           login_required = FALSE",
    )
    .bind(snapshot.item_id)
    .bind(user_id)
    .bind(&snapshot.encrypted_access_token)
    .bind(snapshot.institution_name)
    .bind(snapshot.cursor)
    .execute(&mut *tx)
    .await?;

    for account in snapshot.accounts {
        sqlx::query(
            "INSERT INTO plaid_accounts (
               account_id, user_id, item_id, name, official_name, mask, type, subtype,
               current_balance, available_balance, iso_currency_code
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (account_id) DO UPDATE SET
               user_id = EXCLUDED.user_id,
               item_id = EXCLUDED.item_id,
               name = EXCLUDED.name,
               official_name = EXCLUDED.official_name,
               mask = EXCLUDED.mask,
               type = EXCLUDED.type,
               subtype = EXCLUDED.subtype,
               current_balance = EXCLUDED.current_balance,
               available_balance = EXCLUDED.available_balance,
               iso_currency_code = EXCLUDED.iso_currency_code",
        )
        .bind(&account.account_id)
        .bind(user_id)
        .bind(snapshot.item_id)
        .bind(&account.name)
        .bind(&account.official_name)
        .bind(&account.mask)
        .bind(&account.kind)
        .bind(&account.subtype)
        .bind(account.current_balance)
        .bind(account.available_balance)
        .bind(&account.iso_currency_code)
        .execute(&mut *tx)
        .await?;

        // Today's balance, for the net worth history (FIN-FR-51).
        if let Some(balance) = account.current_balance {
            sqlx::query(
                "INSERT INTO account_balances (account_id, user_id, day, balance)
                 VALUES ($1, $2, CURRENT_DATE, $3)
                 ON CONFLICT (account_id, day) DO UPDATE SET balance = EXCLUDED.balance",
            )
            .bind(&account.account_id)
            .bind(user_id)
            .bind(balance)
            .execute(&mut *tx)
            .await?;
        }
    }

    let account_ids: Vec<&str> = snapshot
        .accounts
        .iter()
        .map(|a| a.account_id.as_str())
        .collect();
    sqlx::query("DELETE FROM plaid_accounts WHERE item_id = $1 AND NOT (account_id = ANY($2))")
        .bind(snapshot.item_id)
        .bind(&account_ids)
        .execute(&mut *tx)
        .await?;

    let new_ids = if snapshot.transactions.is_empty() {
        Vec::new()
    } else {
        upsert_transactions(&mut tx, user_id, snapshot.transactions).await?
    };

    if !snapshot.removed_transaction_ids.is_empty() {
        sqlx::query(
            "DELETE FROM transactions WHERE user_id = $1 AND source = 'plaid' AND id = ANY($2)",
        )
        .bind(user_id)
        .bind(snapshot.removed_transaction_ids)
        .execute(&mut *tx)
        .await?;
    }

    if snapshot.prune_missing_transactions {
        // Only this item's accounts, so other connected banks are left alone.
        let kept_ids: Vec<&str> = snapshot
            .transactions
            .iter()
            .map(|t| t.transaction_id.as_str())
            .collect();
        sqlx::query(
            "DELETE FROM transactions
             WHERE user_id = $1 AND source = 'plaid' AND account_id = ANY($2) AND NOT (id = ANY($3))",
        )
        .bind(user_id)
        .bind(&account_ids)
        .bind(&kept_ids)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    // Outside the transaction so a failure here doesn't undo the sync itself. The user's rules
    // come first; the automatic guesses only fill what is still uncategorized.
    super::category_rules::apply_to_new(db, user_id, &new_ids).await?;
    auto_categorize(db, user_id).await
}

/// Inserts or updates many transactions with one statement, one array per column.
/// `flow` and `category_id` are only set on insert, so the user's own choices are kept.
/// Returns the ids of the transactions that were new.
async fn upsert_transactions(
    tx: &mut sqlx::PgConnection,
    user_id: &str,
    transactions: &[BankTransaction],
) -> AppResult<Vec<String>> {
    let ids: Vec<&str> = transactions
        .iter()
        .map(|t| t.transaction_id.as_str())
        .collect();
    let flows: Vec<&str> = transactions.iter().map(|t| t.flow.as_str()).collect();
    let names: Vec<&str> = transactions.iter().map(|t| t.name.as_str()).collect();
    let amounts: Vec<f64> = transactions.iter().map(|t| t.amount).collect();
    let dates: Vec<&str> = transactions.iter().map(|t| t.date.as_str()).collect();
    let account_ids: Vec<&str> = transactions.iter().map(|t| t.account_id.as_str()).collect();
    let merchants: Vec<Option<&str>> = transactions
        .iter()
        .map(|t| t.merchant_name.as_deref())
        .collect();
    let currencies: Vec<Option<&str>> = transactions
        .iter()
        .map(|t| t.iso_currency_code.as_deref())
        .collect();
    let categories: Vec<String> = transactions
        .iter()
        .map(|t| serde_json::to_string(&t.category))
        .collect::<Result<_, _>>()?;
    let pending: Vec<bool> = transactions.iter().map(|t| t.pending).collect();
    let pfc: Vec<Option<&str>> = transactions
        .iter()
        .map(|t| t.personal_finance_category.as_deref())
        .collect();
    let pfc_detailed: Vec<Option<&str>> = transactions
        .iter()
        .map(|t| t.personal_finance_category_detailed.as_deref())
        .collect();

    let rows: Vec<(String, bool)> = sqlx::query_as(
        "INSERT INTO transactions (
           id, user_id, source, flow, name, amount, date, account_id, merchant_name, iso_currency_code,
           plaid_category, pending, personal_finance_category, personal_finance_category_detailed
         )
         SELECT u.id, $1, 'plaid', u.flow, u.name, u.amount, u.date::date, u.account_id, u.merchant_name,
                u.iso_currency_code, u.category::jsonb, u.pending, u.pfc, u.pfc_detailed
         FROM UNNEST(
           $2::text[], $3::text[], $4::text[], $5::float8[], $6::text[], $7::text[],
           $8::text[], $9::text[], $10::text[], $11::bool[], $12::text[], $13::text[]
         ) AS u(id, flow, name, amount, date, account_id, merchant_name, iso_currency_code,
                category, pending, pfc, pfc_detailed)
         ON CONFLICT (id) DO UPDATE SET
           user_id = EXCLUDED.user_id,
           name = EXCLUDED.name,
           amount = EXCLUDED.amount,
           date = EXCLUDED.date,
           account_id = EXCLUDED.account_id,
           merchant_name = EXCLUDED.merchant_name,
           iso_currency_code = EXCLUDED.iso_currency_code,
           plaid_category = EXCLUDED.plaid_category,
           pending = EXCLUDED.pending,
           personal_finance_category = EXCLUDED.personal_finance_category,
           personal_finance_category_detailed = EXCLUDED.personal_finance_category_detailed,
           updated_at = NOW()
         RETURNING id, (xmax = 0) AS inserted",
    )
    .bind(user_id)
    .bind(&ids)
    .bind(&flows)
    .bind(&names)
    .bind(&amounts)
    .bind(&dates)
    .bind(&account_ids)
    .bind(&merchants)
    .bind(&currencies)
    .bind(&categories)
    .bind(&pending)
    .bind(&pfc)
    .bind(&pfc_detailed)
    .fetch_all(tx)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, inserted)| inserted.then_some(id))
        .collect())
}

/// Gives a category to synced transactions that have none, never touching ones that already do:
/// first from Plaid's own category (mapped to a default category), then by matching keywords
/// against the name, from the user's own categories first, then the defaults. Another user's
/// categories are never used.
async fn auto_categorize(db: &PgPool, user_id: &str) -> AppResult<()> {
    const NOT_A_TRANSFER: &str = "COALESCE(t.personal_finance_category_detailed, '') != 'TRANSFER_OUT_CREDIT_CARD_PAYMENT'
       AND NOT (t.personal_finance_category = 'TRANSFER_IN'
                AND COALESCE(t.personal_finance_category_detailed, '') IN ('TRANSFER_IN_ACCOUNT_TRANSFER', 'TRANSFER_IN_SAVINGS'))";

    sqlx::query(&format!(
        "UPDATE transactions t
         SET category_id = c.id
         FROM categories c
         WHERE t.user_id = $1
           AND t.source = 'plaid'
           AND t.category_id IS NULL
           AND t.personal_finance_category IS NOT NULL
           AND {NOT_A_TRANSFER}
           AND c.user_id IS NULL
           AND c.type = t.flow
           AND c.name = CASE t.personal_finance_category
             WHEN 'FOOD_AND_DRINK'       THEN 'Food'
             WHEN 'ENTERTAINMENT'        THEN 'Entertainment'
             WHEN 'GENERAL_MERCHANDISE'  THEN 'Shopping'
             WHEN 'HOME_IMPROVEMENT'     THEN 'Housing'
             WHEN 'MEDICAL'              THEN 'Healthcare'
             WHEN 'PERSONAL_CARE'        THEN 'Shopping'
             WHEN 'TRANSPORTATION'       THEN 'Transport'
             WHEN 'TRAVEL'               THEN 'Transport'
             WHEN 'LOAN_PAYMENTS'        THEN 'Debt Payments'
             WHEN 'RENT_AND_UTILITIES'   THEN
               CASE
                 WHEN t.personal_finance_category_detailed ILIKE '%RENT%'
                   OR t.personal_finance_category_detailed ILIKE '%MORTGAGE%'
                   OR t.personal_finance_category_detailed ILIKE '%HOA%'
                   OR t.personal_finance_category_detailed ILIKE '%HOMEOWNERS%'
                 THEN 'Housing'
                 ELSE 'Utilities'
               END
             ELSE NULL
           END"
    ))
    .bind(user_id)
    .execute(db)
    .await?;

    sqlx::query(&format!(
        "UPDATE transactions t
         SET category_id = (
           SELECT c.id FROM categories c
           WHERE c.type = t.flow
             AND (c.user_id IS NULL OR c.user_id = t.user_id)
             AND EXISTS (
               SELECT 1 FROM unnest(c.keywords) AS kw
               WHERE LOWER(t.name) LIKE '%' || LOWER(kw) || '%'
                  OR LOWER(COALESCE(t.merchant_name, '')) LIKE '%' || LOWER(kw) || '%'
             )
           ORDER BY c.user_id NULLS LAST, c.name
           LIMIT 1
         )
         WHERE t.user_id = $1
           AND t.source = 'plaid'
           AND t.category_id IS NULL
           AND {NOT_A_TRANSFER}"
    ))
    .bind(user_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Disconnects one bank (`item_id`) or all of the user's banks, deleting their synced transactions.
pub async fn disconnect(db: &PgPool, user_id: &str, item_id: Option<&str>) -> AppResult<()> {
    let mut tx = db.begin().await?;
    match item_id {
        Some(item_id) => {
            sqlx::query(
                "DELETE FROM transactions
                 WHERE user_id = $1 AND source = 'plaid'
                   AND account_id IN (SELECT account_id FROM plaid_accounts WHERE item_id = $2 AND user_id = $1)",
            )
            .bind(user_id)
            .bind(item_id)
            .execute(&mut *tx)
            .await?;
            // plaid_accounts rows are removed by the foreign key's ON DELETE CASCADE.
            sqlx::query("DELETE FROM plaid_items WHERE item_id = $1 AND user_id = $2")
                .bind(item_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
        None => {
            sqlx::query("DELETE FROM transactions WHERE user_id = $1 AND source = 'plaid'")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query("DELETE FROM plaid_items WHERE user_id = $1")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
