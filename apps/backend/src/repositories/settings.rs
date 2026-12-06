use sqlx::{FromRow, PgPool};

use crate::error::AppResult;
use crate::models::InvestmentSettings;

#[derive(FromRow)]
struct SettingsRow {
    annual_return: f64,
    years: f64,
    initial_amount: f64,
    dividend_yield: f64,
    income_growth: f64,
    expense_growth: f64,
}

/// The user's saved settings, or the defaults if they never saved any.
pub async fn get(db: &PgPool, user_id: &str) -> AppResult<InvestmentSettings> {
    let row: Option<SettingsRow> = sqlx::query_as(
        "SELECT annual_return::float8 AS annual_return, years::float8 AS years,
                initial_amount::float8 AS initial_amount, dividend_yield::float8 AS dividend_yield,
                income_growth::float8 AS income_growth, expense_growth::float8 AS expense_growth
         FROM investment_settings WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?;

    Ok(
        row.map_or_else(InvestmentSettings::default, |row| InvestmentSettings {
            annual_return: row.annual_return,
            years: row.years,
            initial_amount: row.initial_amount,
            dividend_yield: row.dividend_yield,
            income_growth: row.income_growth,
            expense_growth: row.expense_growth,
        }),
    )
}

pub async fn save(db: &PgPool, user_id: &str, settings: &InvestmentSettings) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO investment_settings (
           user_id, annual_return, years, initial_amount, dividend_yield, income_growth, expense_growth, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (user_id) DO UPDATE SET
           annual_return = EXCLUDED.annual_return,
           years = EXCLUDED.years,
           initial_amount = EXCLUDED.initial_amount,
           dividend_yield = EXCLUDED.dividend_yield,
           income_growth = EXCLUDED.income_growth,
           expense_growth = EXCLUDED.expense_growth,
           updated_at = NOW()",
    )
    .bind(user_id)
    .bind(settings.annual_return)
    .bind(settings.years)
    .bind(settings.initial_amount)
    .bind(settings.dividend_yield)
    .bind(settings.income_growth)
    .bind(settings.expense_growth)
    .execute(db)
    .await?;
    Ok(())
}
