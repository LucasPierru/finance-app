use crate::error::{AppError, AppResult};
use crate::models::{BudgetPlan, BudgetPlanItemInput, CreateBudgetPlanBody, FinanceEntryType};
use crate::repositories::budget_plans::{self, NewPlanItem};
use crate::state::AppState;

fn validate_item(item: BudgetPlanItemInput, position: usize) -> AppResult<NewPlanItem> {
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
    })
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
