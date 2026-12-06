use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use sqlx::{FromRow, PgConnection, PgPool};

use crate::error::{AppError, AppResult};
use crate::models::{
    BudgetItemKind, BudgetPlan, BudgetPlanItem, FinanceEntryType, FinanceFrequency,
};

/// A plan item that passed validation, before it is saved.
#[derive(Debug, Clone)]
pub struct NewPlanItem {
    pub category_id: Option<String>,
    pub sub_category_id: Option<String>,
    pub amount: f64,
    pub period: FinanceFrequency,
    pub flow: FinanceEntryType,
    pub kind: BudgetItemKind,
    pub name: Option<String>,
    pub target_amount: Option<f64>,
    pub saved_amount: f64,
    /// Goals only: the first day of the target month.
    pub target_date: Option<NaiveDate>,
}

/// What a buffer or goal needs this month, in cents-rounded dollars. `today` is passed in so the
/// rule can be tested.
pub fn set_aside(
    kind: BudgetItemKind,
    amount: f64,
    target_amount: Option<f64>,
    saved_amount: f64,
    target_date: Option<NaiveDate>,
    today: NaiveDate,
) -> f64 {
    let missing = (target_amount.unwrap_or(0.0) - saved_amount).max(0.0);
    let value = match kind {
        BudgetItemKind::Spending => 0.0,
        BudgetItemKind::Buffer => amount.min(missing),
        BudgetItemKind::Goal => {
            // Months from this one up to (not including) the target month: a purchase in March
            // planned in December leaves December, January and February. At least one, so a goal
            // whose month has come asks for everything that's missing.
            let months = target_date.map_or(1, |date| {
                (date.year() * 12 + date.month0() as i32)
                    - (today.year() * 12 + today.month0() as i32)
            });
            missing / f64::from(months.max(1))
        }
    };
    (value * 100.0).round() / 100.0
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

fn format_date(date: Option<NaiveDate>) -> Option<String> {
    date.map(|d| d.format("%Y-%m-%d").to_string())
}

#[derive(FromRow)]
struct PlanRow {
    id: String,
    name: String,
    is_favorite: bool,
}

#[derive(FromRow)]
struct ItemRow {
    id: String,
    plan_id: String,
    category_id: Option<String>,
    category_name: Option<String>,
    sub_category_id: Option<String>,
    sub_category_name: Option<String>,
    amount: f64,
    period: String,
    flow: Option<String>,
    kind: String,
    name: Option<String>,
    target_amount: Option<f64>,
    saved_amount: f64,
    target_date: Option<NaiveDate>,
}

impl ItemRow {
    fn into_item(self, today: NaiveDate) -> AppResult<BudgetPlanItem> {
        let kind = BudgetItemKind::from_db(&self.kind)?;
        Ok(BudgetPlanItem {
            set_aside: set_aside(
                kind,
                self.amount,
                self.target_amount,
                self.saved_amount,
                self.target_date,
                today,
            ),
            kind,
            name: self.name,
            target_amount: self.target_amount,
            saved_amount: self.saved_amount,
            target_date: format_date(self.target_date),
            id: self.id,
            plan_id: self.plan_id,
            category_id: self.category_id,
            category_name: self.category_name,
            sub_category_id: self.sub_category_id,
            sub_category_name: self.sub_category_name,
            amount: self.amount,
            period: FinanceFrequency::from_db(&self.period)?,
            flow: self
                .flow
                .as_deref()
                .map_or(Ok(FinanceEntryType::Expense), FinanceEntryType::from_db)?,
        })
    }
}

pub async fn list(db: &PgPool, user_id: &str) -> AppResult<Vec<BudgetPlan>> {
    let plans: Vec<PlanRow> = sqlx::query_as(
        "SELECT id, name, is_favorite FROM budget_plans WHERE user_id = $1 ORDER BY created_at ASC",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    if plans.is_empty() {
        return Ok(Vec::new());
    }

    let plan_ids: Vec<&str> = plans.iter().map(|p| p.id.as_str()).collect();
    let items: Vec<ItemRow> = sqlx::query_as(
        "SELECT id, plan_id, category_id, category_name, sub_category_id, sub_category_name,
                amount::float8 AS amount, period, flow, kind, name,
                target_amount::float8 AS target_amount, saved_amount::float8 AS saved_amount,
                target_date
         FROM budget_plan_items WHERE plan_id = ANY($1) ORDER BY created_at ASC",
    )
    .bind(&plan_ids)
    .fetch_all(db)
    .await?;

    let today = today();
    let mut items_by_plan: HashMap<String, Vec<BudgetPlanItem>> = HashMap::new();
    for row in items {
        items_by_plan
            .entry(row.plan_id.clone())
            .or_default()
            .push(row.into_item(today)?);
    }

    Ok(plans
        .into_iter()
        .map(|plan| BudgetPlan {
            items: items_by_plan.remove(&plan.id).unwrap_or_default(),
            id: plan.id,
            name: plan.name,
            is_favorite: plan.is_favorite,
        })
        .collect())
}

/// Looks up the category and sub-category names an item refers to, checking the user can see them
/// (a default or their own) and that they match the item's flow.
async fn resolve_names(
    conn: &mut PgConnection,
    user_id: &str,
    item: &NewPlanItem,
) -> AppResult<(Option<String>, Option<String>)> {
    if let Some(sub_id) = &item.sub_category_id {
        let row: Option<(String, String, String, String)> = sqlx::query_as(
            "SELECT sc.name, c.id, c.name, c.type
             FROM subcategories sc JOIN categories c ON c.id = sc.category_id
             WHERE sc.id = $1 AND (c.user_id IS NULL OR c.user_id = $2)",
        )
        .bind(sub_id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
        let (sub_name, category_id, category_name, category_type) =
            row.ok_or_else(|| AppError::bad_request("Subcategory not found"))?;
        if item
            .category_id
            .as_ref()
            .is_some_and(|id| *id != category_id)
        {
            return Err(AppError::bad_request(
                "The sub-category doesn't belong to that category",
            ));
        }
        if category_type != item.flow.as_str() {
            return Err(AppError::bad_request(format!(
                "Subcategory does not match item flow ({})",
                item.flow.as_str()
            )));
        }
        return Ok((Some(category_name), Some(sub_name)));
    }

    if let Some(category_id) = &item.category_id {
        let name: Option<String> = sqlx::query_scalar(
            "SELECT name FROM categories
                 WHERE id = $1 AND type = $2 AND (user_id IS NULL OR user_id = $3)",
        )
        .bind(category_id)
        .bind(item.flow.as_str())
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
        let name = name.ok_or_else(|| {
            AppError::bad_request(format!(
                "Category not found or does not match flow ({})",
                item.flow.as_str()
            ))
        })?;
        return Ok((Some(name), None));
    }

    Ok((None, None))
}

async fn insert_items(
    conn: &mut PgConnection,
    user_id: &str,
    plan_id: &str,
    items: &[NewPlanItem],
) -> AppResult<Vec<BudgetPlanItem>> {
    let today = today();
    let mut saved = Vec::with_capacity(items.len());
    for item in items {
        let (category_name, sub_category_name) = resolve_names(conn, user_id, item).await?;
        let id = uuid::Uuid::new_v4().to_string();
        let set_aside = set_aside(
            item.kind,
            item.amount,
            item.target_amount,
            item.saved_amount,
            item.target_date,
            today,
        );
        // A goal's monthly amount is computed on every read; the stored one is a snapshot.
        let amount = if item.kind == BudgetItemKind::Goal {
            set_aside
        } else {
            item.amount
        };
        sqlx::query(
            "INSERT INTO budget_plan_items
               (id, plan_id, category_id, category_name, sub_category_id, sub_category_name, amount,
                period, flow, kind, name, target_amount, saved_amount, target_date)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(&id)
        .bind(plan_id)
        .bind(&item.category_id)
        .bind(&category_name)
        .bind(&item.sub_category_id)
        .bind(&sub_category_name)
        .bind(amount)
        .bind(item.period.as_str())
        .bind(item.flow.as_str())
        .bind(item.kind.as_str())
        .bind(&item.name)
        .bind(item.target_amount)
        .bind(item.saved_amount)
        .bind(item.target_date)
        .execute(&mut *conn)
        .await?;

        saved.push(BudgetPlanItem {
            id,
            plan_id: plan_id.to_string(),
            category_id: item.category_id.clone(),
            category_name,
            sub_category_id: item.sub_category_id.clone(),
            sub_category_name,
            amount,
            period: item.period,
            flow: item.flow,
            kind: item.kind,
            name: item.name.clone(),
            target_amount: item.target_amount,
            saved_amount: item.saved_amount,
            target_date: format_date(item.target_date),
            set_aside,
        });
    }
    Ok(saved)
}

pub async fn create(
    db: &PgPool,
    user_id: &str,
    name: &str,
    items: &[NewPlanItem],
) -> AppResult<BudgetPlan> {
    let mut tx = db.begin().await?;
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO budget_plans (id, user_id, name) VALUES ($1, $2, $3)")
        .bind(&id)
        .bind(user_id)
        .bind(name)
        .execute(&mut *tx)
        .await?;
    let items = insert_items(&mut tx, user_id, &id, items).await?;
    tx.commit().await?;
    Ok(BudgetPlan {
        id,
        name: name.to_string(),
        is_favorite: false,
        items,
    })
}

pub async fn update(
    db: &PgPool,
    user_id: &str,
    plan_id: &str,
    name: &str,
    items: &[NewPlanItem],
) -> AppResult<BudgetPlan> {
    let mut tx = db.begin().await?;
    let plan: PlanRow = sqlx::query_as(
        "UPDATE budget_plans SET name = $1, updated_at = NOW() WHERE id = $2 AND user_id = $3
         RETURNING id, name, is_favorite",
    )
    .bind(name)
    .bind(plan_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::not_found("Budget plan not found"))?;

    sqlx::query("DELETE FROM budget_plan_items WHERE plan_id = $1")
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;
    let items = insert_items(&mut tx, user_id, plan_id, items).await?;
    tx.commit().await?;
    Ok(BudgetPlan {
        id: plan.id,
        name: plan.name,
        is_favorite: plan.is_favorite,
        items,
    })
}

/// Marks one plan as the favorite and un-marks all the user's others, in a single statement.
pub async fn set_favorite(db: &PgPool, user_id: &str, plan_id: &str) -> AppResult<()> {
    let mut tx = db.begin().await?;
    let flags: Vec<bool> = sqlx::query_scalar(
        "UPDATE budget_plans SET is_favorite = (id = $1) WHERE user_id = $2 RETURNING is_favorite",
    )
    .bind(plan_id)
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    if !flags.contains(&true) {
        // Unknown plan: dropping `tx` rolls back, so the current favorite is kept.
        return Err(AppError::not_found("Budget plan not found"));
    }
    tx.commit().await?;
    Ok(())
}

pub async fn delete(db: &PgPool, user_id: &str, plan_id: &str) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM budget_plans WHERE id = $1 AND user_id = $2")
        .bind(plan_id)
        .bind(user_id)
        .execute(db)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::not_found("Budget plan not found"));
    }
    Ok(())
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
        let buffer = |saved| {
            set_aside(
                BudgetItemKind::Buffer,
                50.0,
                Some(500.0),
                saved,
                None,
                today,
            )
        };
        assert_eq!(buffer(0.0), 50.0);
        assert_eq!(buffer(480.0), 20.0, "only what is missing");
        assert_eq!(buffer(500.0), 0.0);
        assert_eq!(buffer(650.0), 0.0);
    }

    #[test]
    fn a_goal_spreads_what_is_missing_over_the_months_left() {
        let today = date(2026, 12, 6);
        let goal = |saved, target| {
            set_aside(
                BudgetItemKind::Goal,
                0.0,
                Some(2400.0),
                saved,
                Some(target),
                today,
            )
        };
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
            set_aside(
                BudgetItemKind::Goal,
                0.0,
                Some(1000.0),
                0.0,
                Some(date(2027, 3, 1)),
                today
            ),
            333.33
        );
    }

    #[test]
    fn spending_lines_set_nothing_aside() {
        let today = date(2026, 12, 6);
        assert_eq!(
            set_aside(BudgetItemKind::Spending, 400.0, None, 0.0, None, today),
            0.0
        );
    }
}
