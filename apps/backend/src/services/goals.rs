//! Buffer funds and savings goals: validation, then the repository.

use chrono::NaiveDate;

use crate::error::{AppError, AppResult};
use crate::models::{Goal, GoalCheckInBody, GoalKind, SaveGoalBody};
use crate::repositories::goals::{self, NewGoal};
use crate::state::AppState;

fn positive(value: Option<f64>, message: &str) -> AppResult<f64> {
    match value {
        Some(v) if v.is_finite() && v > 0.0 => Ok(v),
        _ => Err(AppError::bad_request(message)),
    }
}

fn validate(body: SaveGoalBody) -> AppResult<NewGoal> {
    let kind = body
        .kind
        .ok_or_else(|| AppError::bad_request("Kind must be buffer or goal"))?;
    let label = match kind {
        GoalKind::Buffer => "fund",
        GoalKind::Goal => "goal",
    };
    let name = super::required_text(body.name, &format!("The {label}'s name"))?;
    let target_amount = positive(
        body.target_amount,
        "The target amount must be a positive number",
    )?;
    let saved_amount = body.saved_amount.unwrap_or(0.0);
    if !saved_amount.is_finite() || saved_amount < 0.0 {
        return Err(AppError::bad_request("The amount saved can't be negative"));
    }
    let (monthly_amount, target_date) = match kind {
        GoalKind::Buffer => (
            Some(positive(
                body.monthly_amount,
                "The monthly contribution must be a positive number",
            )?),
            None,
        ),
        GoalKind::Goal => {
            let raw = body.target_date.unwrap_or_default();
            let date = parse_month(raw.trim())
                .ok_or_else(|| AppError::bad_request("The target month must look like 2027-03"))?;
            (None, Some(date))
        }
    };
    Ok(NewGoal {
        kind,
        name,
        target_amount,
        saved_amount,
        monthly_amount,
        target_date,
        counts_in_budget: body.counts_in_budget.unwrap_or(true),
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

pub async fn list(state: &AppState, user_id: &str) -> AppResult<Vec<Goal>> {
    goals::list(&state.db, user_id).await
}

pub async fn create(state: &AppState, user_id: &str, body: SaveGoalBody) -> AppResult<Goal> {
    goals::create(&state.db, user_id, &validate(body)?).await
}

pub async fn update(
    state: &AppState,
    user_id: &str,
    id: &str,
    body: SaveGoalBody,
) -> AppResult<Goal> {
    goals::update(&state.db, user_id, id, &validate(body)?).await
}

pub async fn delete(state: &AppState, user_id: &str, id: &str) -> AppResult<()> {
    goals::delete(&state.db, user_id, id).await
}

pub async fn check_in(
    state: &AppState,
    user_id: &str,
    id: &str,
    body: GoalCheckInBody,
) -> AppResult<Goal> {
    let amount = match body.amount {
        Some(v) if v.is_finite() && v >= 0.0 => v,
        _ => return Err(AppError::bad_request("Enter an amount of 0 or more")),
    };
    goals::check_in(&state.db, user_id, id, amount).await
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
