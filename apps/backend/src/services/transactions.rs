use std::collections::HashMap;

use chrono::NaiveDate;

use crate::error::{AppError, AppResult};
use crate::models::{
    BankTransaction, CategoryRule, CreateManualTransactionBody, FinanceEntryType,
    PagedTransactionsResult, SortBy, SortDir, TransactionFilters, TransactionSummary,
    UpdateTransactionBody,
};
use crate::repositories::transactions::{self, NewManualTransaction, TransactionOverride};
use crate::repositories::{categories, category_rules};
use crate::state::AppState;

use super::is_month_key;

/// Reads filters from query parameters. Invalid values are ignored rather than rejected.
pub fn parse_filters(query: &HashMap<String, String>) -> TransactionFilters {
    let get = |key: &str| query.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());
    let amount = |key: &str| {
        get(key)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n >= 0.0)
    };

    TransactionFilters {
        month: get("month").filter(|m| is_month_key(m)).map(str::to_string),
        flow: match get("flow") {
            Some("income") => Some(FinanceEntryType::Income),
            Some("expense") => Some(FinanceEntryType::Expense),
            _ => None,
        },
        search: get("search").map(|s| s.chars().take(200).collect()),
        min_amount: amount("minAmount"),
        max_amount: amount("maxAmount"),
        category_id: get("categoryId").map(str::to_string),
        sub_category_id: get("subCategoryId").map(str::to_string),
        counted: match get("counted") {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        },
        uncategorized: get("uncategorized") == Some("true"),
        sort_by: match get("sortBy") {
            Some("date") => Some(SortBy::Date),
            Some("name") => Some(SortBy::Name),
            Some("amount") => Some(SortBy::Amount),
            _ => None,
        },
        sort_dir: match get("sortDir") {
            Some("asc") => Some(SortDir::Asc),
            Some("desc") => Some(SortDir::Desc),
            _ => None,
        },
    }
}

/// True for a valid `YYYY-MM` before the current month: that data won't change, so it can be cached.
pub fn is_past_month(month: Option<&str>) -> bool {
    let current = chrono::Utc::now().format("%Y-%m").to_string();
    month.is_some_and(|m| is_month_key(m) && m < current.as_str())
}

pub async fn summary(
    state: &AppState,
    user_id: &str,
    filters: &TransactionFilters,
) -> AppResult<TransactionSummary> {
    transactions::summary(&state.db, user_id, filters).await
}

pub async fn list(
    state: &AppState,
    user_id: &str,
    query: &HashMap<String, String>,
) -> AppResult<PagedTransactionsResult> {
    let int = |key: &str| query.get(key).and_then(|v| v.trim().parse::<i64>().ok());
    let page = int("page").filter(|p| *p >= 1).unwrap_or(1);
    let page_size = int("pageSize").filter(|p| *p >= 1).unwrap_or(20).min(100);
    transactions::paged(&state.db, user_id, &parse_filters(query), page, page_size).await
}

pub async fn create_manual(
    state: &AppState,
    user_id: &str,
    body: CreateManualTransactionBody,
) -> AppResult<BankTransaction> {
    let name = super::required_text(body.name, "name")?;
    let date = body.date.unwrap_or_default();
    if NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() || date.len() != 10 {
        return Err(AppError::bad_request("date must be YYYY-MM-DD"));
    }
    let amount = body
        .amount
        .filter(|a| a.is_finite() && *a >= 0.0)
        .ok_or_else(|| AppError::bad_request("amount must be a non-negative number"))?;
    let flow = body
        .flow
        .ok_or_else(|| AppError::bad_request("flow must be 'income' or 'expense'"))?;
    categories::check_usable(
        &state.db,
        user_id,
        body.category_id.as_deref(),
        body.sub_category_id.as_deref(),
    )
    .await?;

    let new = NewManualTransaction {
        name,
        date,
        amount,
        flow,
        category_id: body.category_id,
        sub_category_id: body.sub_category_id,
    };
    transactions::create_manual(&state.db, user_id, &new).await
}

pub async fn update(
    state: &AppState,
    user_id: &str,
    id: &str,
    body: UpdateTransactionBody,
) -> AppResult<BankTransaction> {
    categories::check_usable(
        &state.db,
        user_id,
        body.category_id.as_deref(),
        body.sub_category_id.as_deref(),
    )
    .await?;
    let change = TransactionOverride {
        category_id: body.category_id,
        sub_category_id: body.sub_category_id,
        flow: body.flow,
        is_internal: body.is_internal,
    };
    if body.apply_to_similar == Some(true) {
        transactions::update_similar(&state.db, user_id, id, &change).await?;
        category_rules::save_from_transaction(&state.db, user_id, id, &change).await?;
    }
    transactions::update_override(&state.db, user_id, id, &change).await
}

pub async fn list_rules(state: &AppState, user_id: &str) -> AppResult<Vec<CategoryRule>> {
    category_rules::list(&state.db, user_id).await
}

pub async fn delete_rule(state: &AppState, user_id: &str, id: &str) -> AppResult<()> {
    category_rules::delete(&state.db, user_id, id).await
}

pub async fn delete(state: &AppState, user_id: &str, id: &str) -> AppResult<()> {
    transactions::delete(&state.db, user_id, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_filters_and_ignores_invalid_values() {
        let query: HashMap<String, String> = [
            ("month", "2026-02"),
            ("flow", "sideways"),
            ("minAmount", "-5"),
            ("maxAmount", "100.5"),
            ("sortBy", "amount; DROP TABLE users"),
            ("sortDir", "asc"),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();

        let filters = parse_filters(&query);
        assert_eq!(filters.month.as_deref(), Some("2026-02"));
        assert_eq!(filters.flow, None);
        assert_eq!(filters.min_amount, None);
        assert_eq!(filters.max_amount, Some(100.5));
        assert_eq!(filters.sort_by, None);
        assert_eq!(filters.sort_dir, Some(SortDir::Asc));
    }

    #[test]
    fn past_months() {
        assert!(is_past_month(Some("2000-01")));
        assert!(!is_past_month(Some("2999-01")));
        assert!(!is_past_month(Some("garbage")));
        assert!(!is_past_month(None));
    }
}
