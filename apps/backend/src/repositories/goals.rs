//! Buffer funds and savings goals, and their monthly check-ins.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use sqlx::{FromRow, PgExecutor, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::{Goal, GoalCheckIn, GoalKind, GoalStatus};

/// A goal that passed validation, before it is saved.
#[derive(Debug, Clone)]
pub struct NewGoal {
    pub kind: GoalKind,
    pub name: String,
    pub target_amount: f64,
    pub saved_amount: f64,
    pub monthly_amount: Option<f64>,
    pub target_date: Option<NaiveDate>,
    pub counts_in_budget: bool,
}

/// How many months of check-ins a goal carries.
const HISTORY_MONTHS: u32 = 12;

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The first day of `date`'s month.
pub fn month_of(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// What to put aside in `today`'s month, given what was saved before that month, in
/// cents-rounded dollars. A buffer gets its contribution, capped at what is missing. A goal
/// spreads what is missing over the months from this one up to (not including) the target month:
/// a purchase in March planned in December leaves December, January and February. At least one,
/// so a goal whose month has come asks for everything that's missing.
pub fn monthly_need(
    kind: GoalKind,
    target_amount: f64,
    saved_before: f64,
    monthly_amount: Option<f64>,
    target_date: Option<NaiveDate>,
    today: NaiveDate,
) -> f64 {
    let missing = (target_amount - saved_before).max(0.0);
    let value = match kind {
        GoalKind::Buffer => monthly_amount.unwrap_or(0.0).min(missing),
        GoalKind::Goal => {
            let months = target_date.map_or(1, |date| {
                (date.year() * 12 + date.month0() as i32)
                    - (today.year() * 12 + today.month0() as i32)
            });
            missing / f64::from(months.max(1))
        }
    };
    (value * 100.0).round() / 100.0
}

#[derive(FromRow)]
struct GoalRow {
    id: String,
    kind: String,
    name: String,
    target_amount: f64,
    saved_amount: f64,
    monthly_amount: Option<f64>,
    target_date: Option<NaiveDate>,
    counts_in_budget: bool,
}

#[derive(FromRow)]
struct CheckInRow {
    goal_id: String,
    month: NaiveDate,
    amount: f64,
}

const GOAL_COLUMNS: &str = "id, kind, name, target_amount::float8 AS target_amount, \
     saved_amount::float8 AS saved_amount, monthly_amount::float8 AS monthly_amount, \
     target_date, counts_in_budget";

impl GoalRow {
    /// `check_ins` are this goal's, newest first.
    fn into_goal(self, check_ins: Vec<CheckInRow>, today: NaiveDate) -> AppResult<Goal> {
        let kind = GoalKind::from_db(&self.kind)?;
        let month = month_of(today);
        let this_month = check_ins
            .iter()
            .find(|c| c.month == month)
            .map(|c| c.amount);
        // This month's need comes from what was saved before it, so answering the check-in
        // doesn't change it.
        let saved_before = (self.saved_amount - this_month.unwrap_or(0.0)).max(0.0);
        let monthly_need = monthly_need(
            kind,
            self.target_amount,
            saved_before,
            self.monthly_amount,
            self.target_date,
            today,
        );
        let status = match kind {
            _ if self.saved_amount < self.target_amount => GoalStatus::Active,
            GoalKind::Buffer => GoalStatus::Full,
            GoalKind::Goal => GoalStatus::Done,
        };
        Ok(Goal {
            id: self.id,
            kind,
            name: self.name,
            target_amount: self.target_amount,
            saved_amount: self.saved_amount,
            monthly_amount: self.monthly_amount,
            target_date: self.target_date.map(|d| d.format("%Y-%m-%d").to_string()),
            counts_in_budget: self.counts_in_budget,
            status,
            monthly_need,
            this_month,
            budget_amount: if self.counts_in_budget {
                this_month.unwrap_or(monthly_need)
            } else {
                0.0
            },
            check_ins: check_ins
                .into_iter()
                .map(|c| GoalCheckIn {
                    month: c.month.format("%Y-%m").to_string(),
                    amount: c.amount,
                })
                .collect(),
        })
    }
}

async fn with_check_ins<'e>(
    db: impl PgExecutor<'e>,
    rows: Vec<GoalRow>,
    today: NaiveDate,
) -> AppResult<Vec<Goal>> {
    let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
    let since = month_of(today)
        .checked_sub_months(Months::new(HISTORY_MONTHS - 1))
        .unwrap_or(today);
    let check_ins: Vec<CheckInRow> = sqlx::query_as(
        "SELECT goal_id, month, amount::float8 AS amount FROM goal_check_ins
         WHERE goal_id = ANY($1) AND month >= $2 ORDER BY month DESC",
    )
    .bind(&ids)
    .bind(since)
    .fetch_all(db)
    .await?;
    let mut by_goal: HashMap<String, Vec<CheckInRow>> = HashMap::new();
    for check_in in check_ins {
        by_goal
            .entry(check_in.goal_id.clone())
            .or_default()
            .push(check_in);
    }
    rows.into_iter()
        .map(|row| {
            let check_ins = by_goal.remove(&row.id).unwrap_or_default();
            row.into_goal(check_ins, today)
        })
        .collect()
}

pub async fn list(db: &PgPool, user_id: &str) -> AppResult<Vec<Goal>> {
    let rows: Vec<GoalRow> = sqlx::query_as(&format!(
        "SELECT {GOAL_COLUMNS} FROM goals WHERE user_id = $1 ORDER BY created_at ASC, id"
    ))
    .bind(user_id)
    .fetch_all(db)
    .await?;
    with_check_ins(db, rows, today()).await
}

async fn get(db: &PgPool, user_id: &str, id: &str) -> AppResult<Goal> {
    let row: Option<GoalRow> = sqlx::query_as(&format!(
        "SELECT {GOAL_COLUMNS} FROM goals WHERE id = $1 AND user_id = $2"
    ))
    .bind(id)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    let row = row.ok_or_else(|| AppError::not_found("Goal not found"))?;
    with_check_ins(db, vec![row], today())
        .await?
        .pop()
        .ok_or_else(|| AppError::not_found("Goal not found"))
}

pub async fn create(db: &PgPool, user_id: &str, goal: &NewGoal) -> AppResult<Goal> {
    let id: String = sqlx::query_scalar(
        "INSERT INTO goals (user_id, kind, name, target_amount, saved_amount, monthly_amount,
                            target_date, counts_in_budget)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(user_id)
    .bind(goal.kind.as_str())
    .bind(&goal.name)
    .bind(goal.target_amount)
    .bind(goal.saved_amount)
    .bind(goal.monthly_amount)
    .bind(goal.target_date)
    .bind(goal.counts_in_budget)
    .fetch_one(db)
    .await?;
    get(db, user_id, &id).await
}

pub async fn update(db: &PgPool, user_id: &str, id: &str, goal: &NewGoal) -> AppResult<Goal> {
    let result = sqlx::query(
        "UPDATE goals SET kind = $3, name = $4, target_amount = $5, saved_amount = $6,
                          monthly_amount = $7, target_date = $8, counts_in_budget = $9,
                          updated_at = NOW()
         WHERE id = $1 AND user_id = $2",
    )
    .bind(id)
    .bind(user_id)
    .bind(goal.kind.as_str())
    .bind(&goal.name)
    .bind(goal.target_amount)
    .bind(goal.saved_amount)
    .bind(goal.monthly_amount)
    .bind(goal.target_date)
    .bind(goal.counts_in_budget)
    .execute(db)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Goal not found"));
    }
    get(db, user_id, id).await
}

pub async fn delete(db: &PgPool, user_id: &str, id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM goals WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Goal not found"));
    }
    Ok(())
}

/// Records this month's answer and adds it to what is saved. Answering again replaces the
/// earlier answer: only the difference is added.
pub async fn check_in(db: &PgPool, user_id: &str, id: &str, amount: f64) -> AppResult<Goal> {
    let month = month_of(today());
    let mut tx = db.begin().await?;
    let found: Option<String> =
        sqlx::query_scalar("SELECT id FROM goals WHERE id = $1 AND user_id = $2 FOR UPDATE")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
    if found.is_none() {
        return Err(AppError::not_found("Goal not found"));
    }
    let previous: Option<f64> = sqlx::query_scalar(
        "SELECT amount::float8 FROM goal_check_ins WHERE goal_id = $1 AND month = $2",
    )
    .bind(id)
    .bind(month)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO goal_check_ins (goal_id, month, amount) VALUES ($1, $2, $3)
         ON CONFLICT (goal_id, month) DO UPDATE SET amount = EXCLUDED.amount, created_at = NOW()",
    )
    .bind(id)
    .bind(month)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE goals SET saved_amount = GREATEST(saved_amount + $2::numeric - $3::numeric, 0),
                          updated_at = NOW()
         WHERE id = $1",
    )
    .bind(id)
    .bind(amount)
    .bind(previous.unwrap_or(0.0))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(db, user_id, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_buffer_contributes_until_it_is_full() {
        let today = date(2026, 12, 6);
        let buffer = |saved| monthly_need(GoalKind::Buffer, 500.0, saved, Some(50.0), None, today);
        assert_eq!(buffer(0.0), 50.0);
        assert_eq!(buffer(480.0), 20.0, "only what is missing");
        assert_eq!(buffer(500.0), 0.0);
        assert_eq!(buffer(650.0), 0.0);
    }

    #[test]
    fn a_goal_spreads_what_is_missing_over_the_months_left() {
        let today = date(2026, 12, 6);
        let goal =
            |saved, target| monthly_need(GoalKind::Goal, 2400.0, saved, None, Some(target), today);
        // December, January, February before a March purchase.
        assert_eq!(goal(0.0, date(2027, 3, 1)), 800.0);
        assert_eq!(goal(900.0, date(2027, 3, 1)), 500.0);
        assert_eq!(goal(0.0, date(2027, 2, 1)), 1200.0);
        assert_eq!(goal(0.0, date(2027, 6, 1)), 400.0);
        // The target month has come, or passed: everything missing, now.
        assert_eq!(goal(400.0, date(2026, 12, 1)), 2000.0);
        assert_eq!(goal(400.0, date(2026, 9, 1)), 2000.0);
        assert_eq!(goal(2400.0, date(2027, 3, 1)), 0.0);
        assert_eq!(
            monthly_need(
                GoalKind::Goal,
                1000.0,
                0.0,
                None,
                Some(date(2027, 3, 1)),
                today
            ),
            333.33
        );
    }

    fn row(kind: &str, saved: f64, counts: bool) -> GoalRow {
        GoalRow {
            id: "g".into(),
            kind: kind.into(),
            name: "MacBook".into(),
            target_amount: 2400.0,
            saved_amount: saved,
            monthly_amount: (kind == "buffer").then_some(200.0),
            target_date: (kind == "goal").then(|| date(2027, 3, 1)),
            counts_in_budget: counts,
        }
    }

    fn answered(amount: f64) -> Vec<CheckInRow> {
        vec![CheckInRow {
            goal_id: "g".into(),
            month: date(2026, 12, 1),
            amount,
        }]
    }

    #[test]
    fn answering_the_check_in_keeps_this_months_need() {
        let today = date(2026, 12, 6);
        let before = row("goal", 0.0, true).into_goal(Vec::new(), today).unwrap();
        assert_eq!(before.monthly_need, 800.0);
        assert_eq!(before.this_month, None);
        assert_eq!(before.budget_amount, 800.0);

        // 800 put aside this month: saved is 800, the need is still December's 800.
        let after = row("goal", 800.0, true)
            .into_goal(answered(800.0), today)
            .unwrap();
        assert_eq!(after.monthly_need, 800.0);
        assert_eq!(after.this_month, Some(800.0));
        assert_eq!(after.budget_amount, 800.0);
        assert_eq!(after.status, GoalStatus::Active);
        assert_eq!(after.check_ins[0].month, "2026-12");

        // Nothing this month: the budget sets nothing aside for it.
        let skipped = row("goal", 0.0, true)
            .into_goal(answered(0.0), today)
            .unwrap();
        assert_eq!(skipped.budget_amount, 0.0);
    }

    #[test]
    fn reached_goals_and_full_buffers_stop_asking() {
        let today = date(2026, 12, 6);
        let done = row("goal", 2400.0, true)
            .into_goal(Vec::new(), today)
            .unwrap();
        assert_eq!(done.status, GoalStatus::Done);
        assert_eq!(done.budget_amount, 0.0);
        let full = row("buffer", 2400.0, true)
            .into_goal(Vec::new(), today)
            .unwrap();
        assert_eq!(full.status, GoalStatus::Full);
        assert_eq!(full.monthly_need, 0.0);
        // Reached this month: it still counts this month.
        let last = row("goal", 2400.0, true)
            .into_goal(answered(800.0), today)
            .unwrap();
        assert_eq!(last.status, GoalStatus::Done);
        assert_eq!(last.budget_amount, 800.0);
    }

    #[test]
    fn a_goal_left_out_of_the_budget_counts_nothing() {
        let today = date(2026, 12, 6);
        let goal = row("goal", 0.0, false)
            .into_goal(Vec::new(), today)
            .unwrap();
        assert_eq!(goal.monthly_need, 800.0);
        assert_eq!(goal.budget_amount, 0.0);
    }
}
