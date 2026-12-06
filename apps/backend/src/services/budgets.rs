use crate::error::{AppError, AppResult};
use chrono::NaiveDate;

use crate::models::{
    BudgetItemKind, BudgetPlan, BudgetPlanItemInput, CreateBudgetPlanBody, FinanceEntryType,
    FinanceFrequency,
};
use crate::repositories::budget_plans::{self, NewPlanItem};
use crate::state::AppState;

fn validate_item(item: BudgetPlanItemInput, position: usize) -> AppResult<NewPlanItem> {
    match item.kind.unwrap_or_default() {
        BudgetItemKind::Spending => validate_spending(item, position),
        kind => validate_fund(kind, item, position),
    }
}

fn validate_spending(item: BudgetPlanItemInput, position: usize) -> AppResult<NewPlanItem> {
    let amount = item.amount.unwrap_or(f64::NAN);
    if !amount.is_finite() || amount <= 0.0 {
        return Err(AppError::bad_request(format!(
            "Item {position}: amount must be a positive number"
        )));
    }
    let period = item.period.ok_or_else(|| {
        AppError::bad_request(format!(
            "Item {position}: period must be weekly, biweekly, monthly, or yearly"
        ))
    })?;
    Ok(NewPlanItem {
        category_id: item.category_id,
        sub_category_id: item.sub_category_id,
        amount,
        period,
        flow: item.flow.unwrap_or(FinanceEntryType::Expense),
        kind: BudgetItemKind::Spending,
        name: None,
        target_amount: None,
        saved_amount: 0.0,
        target_date: None,
    })
}

/// A buffer or a goal: money put aside every month, so always a monthly expense with no category.
fn validate_fund(
    kind: BudgetItemKind,
    item: BudgetPlanItemInput,
    position: usize,
) -> AppResult<NewPlanItem> {
    let label = if kind == BudgetItemKind::Goal {
        "goal"
    } else {
        "fund"
    };
    let name = super::required_text(item.name, &format!("Item {position}: the {label}'s name"))?;
    let target_amount = item.target_amount.unwrap_or(f64::NAN);
    if !target_amount.is_finite() || target_amount <= 0.0 {
        return Err(AppError::bad_request(format!(
            "Item {position}: the target amount must be a positive number"
        )));
    }
    let saved_amount = item.saved_amount.unwrap_or(0.0);
    if !saved_amount.is_finite() || saved_amount < 0.0 {
        return Err(AppError::bad_request(format!(
            "Item {position}: the amount saved can't be negative"
        )));
    }

    let (amount, target_date) = if kind == BudgetItemKind::Goal {
        let raw = item.target_date.unwrap_or_default();
        let date = parse_month(raw.trim()).ok_or_else(|| {
            AppError::bad_request(format!(
                "Item {position}: the target month must look like 2027-03"
            ))
        })?;
        (0.0, Some(date))
    } else {
        let amount = item.amount.unwrap_or(f64::NAN);
        if !amount.is_finite() || amount <= 0.0 {
            return Err(AppError::bad_request(format!(
                "Item {position}: the monthly contribution must be a positive number"
            )));
        }
        (amount, None)
    };

    Ok(NewPlanItem {
        category_id: None,
        sub_category_id: None,
        amount,
        period: FinanceFrequency::Monthly,
        flow: FinanceEntryType::Expense,
        kind,
        name: Some(name),
        target_amount: Some(target_amount),
        saved_amount,
        target_date,
    })
}

/// `2027-03` or `2027-03-15` → 2027-03-01.
fn parse_month(value: &str) -> Option<NaiveDate> {
    let month = value.get(..7)?;
    if value.len() != 7 && NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err() {
        return None;
    }
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()
}

fn validate_plan(body: CreateBudgetPlanBody) -> AppResult<(String, Vec<NewPlanItem>)> {
    let name = super::required_text(body.name, "Budget plan name")?;
    let items = body.items.unwrap_or_default();
    if items.is_empty() {
        return Err(AppError::bad_request("At least one item is required"));
    }
    let items = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| validate_item(item, index + 1))
        .collect::<AppResult<_>>()?;
    Ok((name, items))
}

pub async fn list(state: &AppState, user_id: &str) -> AppResult<Vec<BudgetPlan>> {
    budget_plans::list(&state.db, user_id).await
}

pub async fn create(
    state: &AppState,
    user_id: &str,
    body: CreateBudgetPlanBody,
) -> AppResult<BudgetPlan> {
    let (name, items) = validate_plan(body)?;
    budget_plans::create(&state.db, user_id, &name, &items).await
}

pub async fn update(
    state: &AppState,
    user_id: &str,
    plan_id: &str,
    body: CreateBudgetPlanBody,
) -> AppResult<BudgetPlan> {
    let (name, items) = validate_plan(body)?;
    budget_plans::update(&state.db, user_id, plan_id, &name, &items).await
}

pub async fn set_favorite(state: &AppState, user_id: &str, plan_id: &str) -> AppResult<()> {
    budget_plans::set_favorite(&state.db, user_id, plan_id).await
}

pub async fn delete(state: &AppState, user_id: &str, plan_id: &str) -> AppResult<()> {
    budget_plans::delete(&state.db, user_id, plan_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_months_are_stored_as_the_first_day() {
        let first = NaiveDate::from_ymd_opt(2027, 3, 1);
        assert_eq!(parse_month("2027-03"), first);
        assert_eq!(parse_month("2027-03-15"), first);
        for bad in ["", "2027", "2027-13", "March", "2027-03-40", "2027-03x"] {
            assert_eq!(parse_month(bad), None, "{bad}");
        }
    }
}
