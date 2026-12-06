//! Categories, recurring entries (revenues and costs), investment settings and the combined
//! financial profile.

use std::collections::HashMap;

use crate::error::{AppError, AppResult};
use crate::models::{
    CreateCategoryBody, CreateEntryBody, FinanceCategory, FinanceEntry, FinanceEntryItem,
    FinanceEntryType, FinanceFrequency, FinanceItem, FinanceState, InvestmentSettings,
    UpdateSettingsBody,
};
use crate::repositories::entries::{self, ResolvedEntry};
use crate::repositories::{categories, settings};
use crate::state::AppState;

use super::{optional_text, required_number, required_text};

// ── Categories ────────────────────────────────────────────────────────────────

/// The shared default categories plus the user's own.
pub async fn list_categories(state: &AppState, user_id: &str) -> AppResult<Vec<FinanceCategory>> {
    categories::list(&state.db, user_id).await
}

/// Returns the category with that name (any case) among the defaults and the user's own, or
/// creates it for this user only.
pub async fn add_category(
    state: &AppState,
    user_id: &str,
    body: CreateCategoryBody,
) -> AppResult<FinanceCategory> {
    let kind = body
        .kind
        .ok_or_else(|| AppError::bad_request("type must be income or expense"))?;
    let name = required_text(body.name, "Category name")?;
    match categories::find_by_name(&state.db, user_id, &name, kind).await? {
        Some(existing) => Ok(existing),
        None => categories::create(&state.db, user_id, kind, &name).await,
    }
}

// ── Recurring entries ─────────────────────────────────────────────────────────

/// An entry after validation, before its category is resolved.
struct ValidEntry {
    id: Option<String>,
    name: String,
    category_id: Option<String>,
    category_name: Option<String>,
    amount: f64,
    raw_amount: String,
    frequency: FinanceFrequency,
}

#[allow(clippy::too_many_arguments)]
fn validate_entry(
    id: Option<String>,
    name: Option<String>,
    category_id: Option<String>,
    category_name: Option<String>,
    amount: Option<f64>,
    raw_amount: Option<String>,
    frequency: Option<FinanceFrequency>,
) -> AppResult<ValidEntry> {
    let entry = ValidEntry {
        id: optional_text(id, "id")?,
        name: required_text(name, "name")?,
        category_id: optional_text(category_id, "categoryId")?,
        category_name: optional_text(category_name, "categoryName")?,
        amount: required_number(amount, "amount")?,
        raw_amount: required_text(raw_amount, "rawAmount")?,
        frequency: frequency.ok_or_else(|| AppError::bad_request("frequency is required"))?,
    };
    if entry.category_id.is_none() && entry.category_name.is_none() {
        return Err(AppError::bad_request(
            "Either categoryId or categoryName is required",
        ));
    }
    Ok(entry)
}

fn validate_item(item: FinanceEntryItem) -> AppResult<ValidEntry> {
    // In a full replacement every entry must already have an id.
    let id = required_text(item.id, "id")?;
    validate_entry(
        Some(id),
        item.name,
        item.category_id,
        item.category_name,
        item.amount,
        item.raw_amount,
        item.frequency,
    )
}

/// Finds the entry's category by id, or by name/keyword, creating it for the user if the name is
/// new. `cache` avoids repeating lookups when resolving many entries at once.
async fn resolve_category(
    state: &AppState,
    user_id: &str,
    kind: FinanceEntryType,
    entry: ValidEntry,
    cache: &mut HashMap<String, FinanceCategory>,
) -> AppResult<ResolvedEntry> {
    let category = if let Some(id) = &entry.category_id {
        let key = format!("id:{id}");
        match cache.get(&key) {
            Some(category) => category.clone(),
            None => {
                let category = categories::find_by_id(&state.db, user_id, id, kind)
                    .await?
                    .ok_or_else(|| AppError::bad_request("Unknown categoryId for finance item"))?;
                cache.insert(key, category.clone());
                category
            }
        }
    } else {
        let name = entry.category_name.as_deref().unwrap_or_default();
        let key = format!("name:{}:{}", kind.as_str(), name.to_lowercase());
        match cache.get(&key) {
            Some(category) => category.clone(),
            None => {
                let found = match categories::find_by_name(&state.db, user_id, name, kind).await? {
                    Some(category) => Some(category),
                    None => categories::find_by_keyword(&state.db, user_id, name, kind).await?,
                };
                let category = match found {
                    Some(category) => category,
                    None => categories::create(&state.db, user_id, kind, name).await?,
                };
                cache.insert(key, category.clone());
                category
            }
        }
    };

    Ok(ResolvedEntry {
        id: entry.id,
        name: entry.name,
        category_id: category.id,
        amount: entry.amount,
        raw_amount: entry.raw_amount,
        frequency: entry.frequency,
    })
}

pub async fn list_entries(
    state: &AppState,
    user_id: &str,
    kind: Option<&str>,
) -> AppResult<Vec<FinanceEntry>> {
    let kind = match kind.unwrap_or_default() {
        "" => None,
        "income" => Some(FinanceEntryType::Income),
        "expense" => Some(FinanceEntryType::Expense),
        _ => {
            return Err(AppError::bad_request(
                "Query param type must be income or expense",
            ))
        }
    };
    entries::list(&state.db, user_id, kind).await
}

pub async fn add_entry(
    state: &AppState,
    user_id: &str,
    body: CreateEntryBody,
) -> AppResult<FinanceItem> {
    let kind = body
        .kind
        .ok_or_else(|| AppError::bad_request("type must be income or expense"))?;
    let entry = validate_entry(
        body.id,
        body.name,
        body.category_id,
        body.category_name,
        body.amount,
        body.raw_amount,
        body.frequency,
    )?;
    let resolved = resolve_category(state, user_id, kind, entry, &mut HashMap::new()).await?;
    entries::insert(&state.db, user_id, kind, &resolved).await
}

/// Replaces all of the user's revenues (`Income`) or costs (`Expense`) with `items`.
pub async fn replace_entries(
    state: &AppState,
    user_id: &str,
    kind: FinanceEntryType,
    items: Vec<FinanceEntryItem>,
) -> AppResult<Vec<FinanceItem>> {
    // Validate everything first so a bad item doesn't leave new categories behind.
    let valid = items
        .into_iter()
        .map(validate_item)
        .collect::<AppResult<Vec<_>>>()?;
    let mut cache = HashMap::new();
    let mut resolved = Vec::with_capacity(valid.len());
    for entry in valid {
        resolved.push(resolve_category(state, user_id, kind, entry, &mut cache).await?);
    }
    entries::replace_all(&state.db, user_id, kind, &resolved).await
}

// ── Settings and profile ──────────────────────────────────────────────────────

pub async fn get_settings(state: &AppState, user_id: &str) -> AppResult<InvestmentSettings> {
    settings::get(&state.db, user_id).await
}

pub async fn update_settings(
    state: &AppState,
    user_id: &str,
    body: Option<UpdateSettingsBody>,
) -> AppResult<InvestmentSettings> {
    let settings = match body {
        None => InvestmentSettings::default(),
        Some(body) => {
            // The projection-page fields are optional: when left out, the saved value is kept.
            let saved = settings::get(&state.db, user_id).await?;
            let keep = |value: Option<f64>, field: &str, current: f64| match value {
                None => Ok(current),
                some => required_number(some, field),
            };
            let fi_target = keep(body.fi_target, "fiTarget", saved.fi_target)?;
            if fi_target < 0.0 {
                return Err(AppError::bad_request("fiTarget must not be negative"));
            }
            InvestmentSettings {
                annual_return: required_number(body.annual_return, "annualReturn")?,
                years: required_number(body.years, "years")?,
                initial_amount: required_number(body.initial_amount, "initialAmount")?,
                dividend_yield: required_number(body.dividend_yield, "dividendYield")?,
                income_growth: required_number(body.income_growth, "incomeGrowth")?,
                expense_growth: required_number(body.expense_growth, "expenseGrowth")?,
                fi_target,
                pessimistic_return: keep(
                    body.pessimistic_return,
                    "pessimisticReturn",
                    saved.pessimistic_return,
                )?,
                optimistic_return: keep(
                    body.optimistic_return,
                    "optimisticReturn",
                    saved.optimistic_return,
                )?,
                show_pessimistic: body.show_pessimistic.unwrap_or(saved.show_pessimistic),
                show_optimistic: body.show_optimistic.unwrap_or(saved.show_optimistic),
                inflation_rate: keep(body.inflation_rate, "inflationRate", saved.inflation_rate)?,
                show_real_values: body.show_real_values.unwrap_or(saved.show_real_values),
            }
        }
    };
    settings::save(&state.db, user_id, &settings).await?;
    Ok(settings)
}

pub async fn financial_profile(state: &AppState, user_id: &str) -> AppResult<FinanceState> {
    let (all_entries, categories, investment_settings) = tokio::try_join!(
        entries::list(&state.db, user_id, None),
        categories::list(&state.db, user_id),
        settings::get(&state.db, user_id),
    )?;
    let (revenues, costs) = all_entries
        .into_iter()
        .partition(|e| e.kind == FinanceEntryType::Income);
    Ok(FinanceState {
        revenues,
        costs,
        categories,
        investment_settings,
    })
}
