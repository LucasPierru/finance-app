//! One-off transactions: those synced from Plaid plus manual ones (`source = 'manual'` with no
//! frequency). Filters are added with `QueryBuilder::push_bind`, so user input is always a bound
//! parameter and never pasted into the SQL text.

use sqlx::types::Json;
use sqlx::{FromRow, PgPool, Postgres, QueryBuilder};

use crate::error::{AppError, AppResult};
use crate::models::{
    BankTransaction, CategoryTotal, DailyTotal, FinanceEntryType, PagedTransactionsResult, SortBy,
    SortDir, SubCategoryTotal, TransactionFilters, TransactionSummary,
};

/// True (as SQL, for a row of `transactions` aliased `t`) when the row moves money between the
/// user's own accounts, so counting it would count the same money twice. Such rows are left out of
/// income and expense totals:
///
/// - Everything on a loan account (payments received, disbursements, capitalized interest): it
///   only tracks the debt. A loan payment still counts once, as an expense where the money left.
/// - A payment received on a credit card: not income.
/// - A credit-card payment leaving a bank account, when the payment shows up on one of the user's
///   connected cards within 7 days: the purchases it pays for are already counted. If the card
///   isn't connected, the payment is the only record of that spending, so it stays an expense.
/// - Money arriving from another of the user's accounts or from savings.
/// - Older Plaid categories and names that mark card payments (also used for manual entries).
///
/// ACH rent/mortgage payments arrive as TRANSFER_OUT but are real expenses, so TRANSFER_OUT is
/// deliberately not excluded as a whole.
macro_rules! is_transfer_sql {
    () => {
        "COALESCE(
    (SELECT pa.type FROM plaid_accounts pa WHERE pa.account_id = t.account_id) = 'loan'
    OR (t.flow = 'income' AND t.personal_finance_category = 'LOAN_PAYMENTS'
        AND (SELECT pa.type FROM plaid_accounts pa WHERE pa.account_id = t.account_id) = 'credit')
    OR (t.flow = 'expense'
        AND t.personal_finance_category_detailed IN ('LOAN_PAYMENTS_CREDIT_CARD_PAYMENT', 'TRANSFER_OUT_CREDIT_CARD_PAYMENT')
        AND EXISTS (
          SELECT 1 FROM transactions p JOIN plaid_accounts pa ON pa.account_id = p.account_id
          WHERE p.user_id = t.user_id AND pa.type = 'credit' AND p.account_id <> t.account_id
            AND p.flow = 'income' AND p.amount = t.amount
            AND p.date BETWEEN t.date - 7 AND t.date + 7))
    OR (t.personal_finance_category = 'TRANSFER_IN'
        AND t.personal_finance_category_detailed IN ('TRANSFER_IN_ACCOUNT_TRANSFER', 'TRANSFER_IN_SAVINGS'))
    OR (LOWER(t.plaid_category->>0) = 'transfer' AND LOWER(t.plaid_category->>1) = 'credit card')
    OR LOWER(t.name) LIKE '%credit card payment%'
    OR LOWER(t.name) LIKE '%autopay%',
    FALSE
  )"
    };
}
const IS_TRANSFER: &str = is_transfer_sql!();

/// Columns for `BankTransaction`, reading from a table aliased `t` joined to `c` and `sc`.
pub const TX_COLUMNS: &str = concat!(
    "t.id, t.account_id, TO_CHAR(t.date, 'YYYY-MM-DD') AS date, t.name, t.merchant_name, \
     t.amount::float8 AS amount, t.iso_currency_code, t.plaid_category, t.pending, \
     t.personal_finance_category, t.personal_finance_category_detailed, t.category_id, t.flow, \
     t.is_internal, t.sub_category_id, c.name AS category_name, sc.name AS sub_category_name, (",
    is_transfer_sql!(),
    ") AS is_transfer"
);

pub const TX_JOINS: &str = "LEFT JOIN categories c ON c.id = t.category_id \
     LEFT JOIN subcategories sc ON sc.id = t.sub_category_id";

/// Rows that count as one-off transactions (not recurring entries).
const ONE_OFF: &str = "(t.source = 'plaid' OR (t.source = 'manual' AND t.frequency IS NULL))";

/// Similarity (0..1, pg_trgm) above which "apply to similar" treats two merchant names as the same.
pub const FUZZY_SIMILARITY_THRESHOLD: f64 = 0.45;

#[derive(FromRow)]
pub struct TransactionRow {
    id: String,
    account_id: Option<String>,
    date: String,
    name: String,
    merchant_name: Option<String>,
    amount: f64,
    iso_currency_code: Option<String>,
    plaid_category: Json<serde_json::Value>,
    pending: bool,
    personal_finance_category: Option<String>,
    personal_finance_category_detailed: Option<String>,
    category_id: Option<String>,
    flow: String,
    is_internal: bool,
    sub_category_id: Option<String>,
    category_name: Option<String>,
    sub_category_name: Option<String>,
    is_transfer: bool,
}

impl TransactionRow {
    pub fn into_model(self) -> AppResult<BankTransaction> {
        use super::non_empty;
        let category = match self.plaid_category.0 {
            serde_json::Value::Array(values) => values
                .into_iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        };
        Ok(BankTransaction {
            transaction_id: self.id,
            account_id: self.account_id.unwrap_or_default(),
            date: self.date,
            name: self.name,
            merchant_name: non_empty(self.merchant_name),
            amount: self.amount,
            iso_currency_code: non_empty(self.iso_currency_code),
            category,
            pending: self.pending,
            flow: FinanceEntryType::from_db(&self.flow)?,
            personal_finance_category: non_empty(self.personal_finance_category),
            personal_finance_category_detailed: non_empty(self.personal_finance_category_detailed),
            category_id: non_empty(self.category_id),
            category_name: non_empty(self.category_name),
            sub_category_id: non_empty(self.sub_category_id),
            sub_category_name: non_empty(self.sub_category_name),
            is_internal: self.is_internal,
            is_transfer: self.is_transfer,
        })
    }
}

pub fn into_models(rows: Vec<TransactionRow>) -> AppResult<Vec<BankTransaction>> {
    rows.into_iter().map(TransactionRow::into_model).collect()
}

/// Starts a query with `head`, then appends `WHERE` with the user and filter conditions.
fn filtered<'a>(
    head: &str,
    user_id: &str,
    filters: &TransactionFilters,
    exclude_internal: bool,
) -> QueryBuilder<'a, Postgres> {
    let mut qb = QueryBuilder::new(head);
    qb.push(" WHERE t.user_id = ")
        .push_bind(user_id.to_string());
    qb.push(" AND ").push(ONE_OFF);
    if exclude_internal {
        qb.push(" AND NOT t.is_internal");
    }
    if let Some(month) = &filters.month {
        qb.push(" AND TO_CHAR(t.date, 'YYYY-MM') = ")
            .push_bind(month.clone());
    }
    if let Some(flow) = filters.flow {
        qb.push(" AND t.flow = ").push_bind(flow.as_str());
    }
    if let Some(search) = &filters.search {
        let pattern = format!("%{search}%");
        qb.push(" AND (t.name ILIKE ").push_bind(pattern.clone());
        qb.push(" OR t.merchant_name ILIKE ")
            .push_bind(pattern)
            .push(")");
    }
    if let Some(min) = filters.min_amount {
        qb.push(" AND t.amount >= ").push_bind(min);
    }
    if let Some(max) = filters.max_amount {
        qb.push(" AND t.amount <= ").push_bind(max);
    }
    if let Some(category_id) = &filters.category_id {
        qb.push(" AND t.category_id = ")
            .push_bind(category_id.clone());
    }
    if let Some(sub_category_id) = &filters.sub_category_id {
        qb.push(" AND t.sub_category_id = ")
            .push_bind(sub_category_id.clone());
    }
    if filters.uncategorized {
        qb.push(format!(
            " AND t.category_id IS NULL AND NOT t.is_internal AND NOT {IS_TRANSFER}"
        ));
    }
    // Same condition the summary uses for its totals.
    match filters.counted {
        Some(true) => qb.push(format!(" AND NOT t.is_internal AND NOT {IS_TRANSFER}")),
        Some(false) => qb.push(format!(" AND (t.is_internal OR {IS_TRANSFER})")),
        None => &mut qb,
    };
    qb
}

#[derive(FromRow)]
struct Totals {
    total_income: f64,
    total_expenses: f64,
    transfer_count: i64,
    expense_count: i64,
    uncategorized_count: i64,
}

#[derive(FromRow)]
struct CategoryTotalRow {
    category: String,
    total_amount: f64,
}

#[derive(FromRow)]
struct SubCategoryTotalRow {
    category_id: Option<String>,
    sub_category_id: String,
    sub_category_name: String,
    total_amount: f64,
}

#[derive(FromRow)]
struct DailyTotalRow {
    day: String,
    total_amount: f64,
}

pub async fn summary(
    db: &PgPool,
    user_id: &str,
    filters: &TransactionFilters,
) -> AppResult<TransactionSummary> {
    let expense_only = format!(" AND t.flow = 'expense' AND NOT {IS_TRANSFER}");

    let mut totals = filtered(
        &format!(
            "SELECT
               COALESCE(SUM(CASE WHEN t.flow = 'income'  AND NOT {IS_TRANSFER} THEN t.amount ELSE 0 END), 0)::float8 AS total_income,
               COALESCE(SUM(CASE WHEN t.flow = 'expense' AND NOT {IS_TRANSFER} THEN t.amount ELSE 0 END), 0)::float8 AS total_expenses,
               COUNT(CASE WHEN {IS_TRANSFER} THEN 1 END) AS transfer_count,
               COUNT(CASE WHEN t.flow = 'expense' AND NOT {IS_TRANSFER} THEN 1 END) AS expense_count,
               COUNT(CASE WHEN t.category_id IS NULL AND NOT {IS_TRANSFER} THEN 1 END) AS uncategorized_count
             FROM transactions t"
        ),
        user_id,
        filters,
        true,
    );

    let mut by_category = filtered(
        "SELECT COALESCE(c.name, t.plaid_category->>0, 'Other') AS category, SUM(t.amount)::float8 AS total_amount
         FROM transactions t LEFT JOIN categories c ON c.id = t.category_id",
        user_id,
        filters,
        true,
    );
    by_category
        .push(&expense_only)
        .push(" GROUP BY 1 ORDER BY total_amount DESC");

    let mut by_sub_category = filtered(
        "SELECT t.category_id, sc.id AS sub_category_id, sc.name AS sub_category_name, SUM(t.amount)::float8 AS total_amount
         FROM transactions t JOIN subcategories sc ON sc.id = t.sub_category_id",
        user_id,
        filters,
        true,
    );
    by_sub_category
        .push(&expense_only)
        .push(" GROUP BY t.category_id, sc.id, sc.name ORDER BY total_amount DESC");

    let mut by_day = filtered(
        "SELECT TO_CHAR(t.date, 'YYYY-MM-DD') AS day, SUM(t.amount)::float8 AS total_amount FROM transactions t",
        user_id,
        filters,
        true,
    );
    by_day
        .push(&expense_only)
        .push(" GROUP BY day ORDER BY day ASC");

    let (totals, by_category, by_sub_category, by_day) = tokio::try_join!(
        totals.build_query_as::<Totals>().fetch_one(db),
        by_category
            .build_query_as::<CategoryTotalRow>()
            .fetch_all(db),
        by_sub_category
            .build_query_as::<SubCategoryTotalRow>()
            .fetch_all(db),
        by_day.build_query_as::<DailyTotalRow>().fetch_all(db),
    )?;

    Ok(TransactionSummary {
        total_income: totals.total_income,
        total_expenses: totals.total_expenses,
        transfer_count: totals.transfer_count,
        expense_transaction_count: totals.expense_count,
        uncategorized_count: totals.uncategorized_count,
        category_breakdown: by_category
            .into_iter()
            .map(|r| CategoryTotal {
                category: r.category,
                total_amount: r.total_amount,
            })
            .collect(),
        sub_category_breakdown: by_sub_category
            .into_iter()
            .map(|r| SubCategoryTotal {
                category_id: r.category_id,
                sub_category_id: r.sub_category_id,
                sub_category_name: r.sub_category_name,
                total_amount: r.total_amount,
            })
            .collect(),
        daily_expense_breakdown: by_day
            .into_iter()
            .map(|r| DailyTotal {
                date: r.day,
                total_amount: r.total_amount,
            })
            .collect(),
    })
}

pub async fn paged(
    db: &PgPool,
    user_id: &str,
    filters: &TransactionFilters,
    page: i64,
    page_size: i64,
) -> AppResult<PagedTransactionsResult> {
    // Sort column and direction come from enums, so only these fixed strings can reach the SQL.
    let sort_column = match filters.sort_by.unwrap_or(SortBy::Date) {
        SortBy::Date => "t.date",
        SortBy::Name => "t.name",
        SortBy::Amount => "t.amount",
    };
    let direction = match filters.sort_dir.unwrap_or(SortDir::Desc) {
        SortDir::Asc => "ASC",
        SortDir::Desc => "DESC",
    };

    let mut count = filtered(
        "SELECT COUNT(*) FROM transactions t",
        user_id,
        filters,
        false,
    );
    let mut data = filtered(
        &format!("SELECT {TX_COLUMNS} FROM transactions t {TX_JOINS}"),
        user_id,
        filters,
        false,
    );
    data.push(format!(
        " ORDER BY {sort_column} {direction}, t.id {direction}"
    ));
    data.push(" LIMIT ").push_bind(page_size);
    data.push(" OFFSET ").push_bind((page - 1) * page_size);

    let (total, rows) = tokio::try_join!(
        count.build_query_scalar::<i64>().fetch_one(db),
        data.build_query_as::<TransactionRow>().fetch_all(db),
    )?;

    Ok(PagedTransactionsResult {
        transactions: into_models(rows)?,
        total,
        page,
        page_size,
        total_pages: (total + page_size - 1) / page_size,
    })
}

pub struct NewManualTransaction {
    pub name: String,
    /// `YYYY-MM-DD`
    pub date: String,
    pub amount: f64,
    pub flow: FinanceEntryType,
    pub category_id: Option<String>,
    pub sub_category_id: Option<String>,
}

pub async fn create_manual(
    db: &PgPool,
    user_id: &str,
    tx: &NewManualTransaction,
) -> AppResult<BankTransaction> {
    let row: TransactionRow = sqlx::query_as(&format!(
        "WITH ins AS (
           INSERT INTO transactions (id, user_id, source, flow, name, amount, date, category_id, sub_category_id)
           VALUES ($1, $2, 'manual', $3, $4, $5, $6::date, $7, $8)
           RETURNING *
         )
         SELECT {TX_COLUMNS} FROM ins t {TX_JOINS}"
    ))
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(user_id)
    .bind(tx.flow.as_str())
    .bind(&tx.name)
    .bind(tx.amount)
    .bind(&tx.date)
    .bind(&tx.category_id)
    .bind(&tx.sub_category_id)
    .fetch_one(db)
    .await?;
    row.into_model()
}

/// What a user can change on a transaction. `None` for flow/is_internal keeps the current value;
/// category and sub-category are always overwritten (`None` clears them).
pub struct TransactionOverride {
    pub category_id: Option<String>,
    pub sub_category_id: Option<String>,
    pub flow: Option<FinanceEntryType>,
    pub is_internal: Option<bool>,
}

pub async fn update_override(
    db: &PgPool,
    user_id: &str,
    transaction_id: &str,
    change: &TransactionOverride,
) -> AppResult<BankTransaction> {
    let row: Option<TransactionRow> = sqlx::query_as(&format!(
        "WITH upd AS (
           UPDATE transactions t
           SET category_id = $3,
               flow = COALESCE($4::text, flow),
               is_internal = COALESCE($5::boolean, is_internal),
               sub_category_id = $6,
               updated_at = NOW()
           WHERE t.id = $1 AND t.user_id = $2 AND {ONE_OFF}
           RETURNING t.*
         )
         SELECT {TX_COLUMNS} FROM upd t {TX_JOINS}"
    ))
    .bind(transaction_id)
    .bind(user_id)
    .bind(&change.category_id)
    .bind(change.flow.map(FinanceEntryType::as_str))
    .bind(change.is_internal)
    .bind(&change.sub_category_id)
    .fetch_optional(db)
    .await?;
    row.ok_or_else(|| AppError::not_found("Transaction not found"))?
        .into_model()
}

/// Applies the same change to every transaction whose merchant (or name) is similar to the given
/// transaction's. Returns how many rows changed.
pub async fn update_similar(
    db: &PgPool,
    user_id: &str,
    transaction_id: &str,
    change: &TransactionOverride,
) -> AppResult<u64> {
    let target: Option<String> = sqlx::query_scalar(&format!(
        "SELECT COALESCE(t.merchant_name, t.name) FROM transactions t WHERE t.id = $1 AND t.user_id = $2 AND {ONE_OFF}"
    ))
    .bind(transaction_id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    let target = target.ok_or_else(|| AppError::not_found("Transaction not found"))?;

    let result = sqlx::query(&format!(
        "UPDATE transactions t
         SET category_id = $1,
             flow = COALESCE($2::text, flow),
             is_internal = COALESCE($3::boolean, is_internal),
             sub_category_id = $4,
             updated_at = NOW()
         WHERE t.user_id = $5 AND {ONE_OFF}
           AND similarity(LOWER(COALESCE(t.merchant_name, t.name)), LOWER($6)) >= $7"
    ))
    .bind(&change.category_id)
    .bind(change.flow.map(FinanceEntryType::as_str))
    .bind(change.is_internal)
    .bind(&change.sub_category_id)
    .bind(user_id)
    .bind(target)
    .bind(FUZZY_SIMILARITY_THRESHOLD)
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

pub async fn delete(db: &PgPool, user_id: &str, transaction_id: &str) -> AppResult<()> {
    let result = sqlx::query(&format!(
        "DELETE FROM transactions t WHERE t.id = $1 AND t.user_id = $2 AND {ONE_OFF}"
    ))
    .bind(transaction_id)
    .bind(user_id)
    .execute(db)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Transaction not found"));
    }
    Ok(())
}
