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
    fi_target: f64,
    pessimistic_return: f64,
    optimistic_return: f64,
    show_pessimistic: bool,
    show_optimistic: bool,
    inflation_rate: f64,
    show_real_values: bool,
}

/// The user's saved settings, or the defaults if they never saved any.
pub async fn get(db: &PgPool, user_id: &str) -> AppResult<InvestmentSettings> {
    let row: Option<SettingsRow> = sqlx::query_as(
        "SELECT annual_return::float8 AS annual_return, years::float8 AS years,
                initial_amount::float8 AS initial_amount, dividend_yield::float8 AS dividend_yield,
                income_growth::float8 AS income_growth, expense_growth::float8 AS expense_growth,
                fi_target::float8 AS fi_target, pessimistic_return::float8 AS pessimistic_return,
                optimistic_return::float8 AS optimistic_return, show_pessimistic, show_optimistic,
                inflation_rate::float8 AS inflation_rate, show_real_values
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
            fi_target: row.fi_target,
            pessimistic_return: row.pessimistic_return,
            optimistic_return: row.optimistic_return,
            show_pessimistic: row.show_pessimistic,
            show_optimistic: row.show_optimistic,
            inflation_rate: row.inflation_rate,
            show_real_values: row.show_real_values,
        }),
    )
}

pub async fn save(db: &PgPool, user_id: &str, settings: &InvestmentSettings) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO investment_settings (
           user_id, annual_return, years, initial_amount, dividend_yield, income_growth, expense_growth,
           fi_target, pessimistic_return, optimistic_return, show_pessimistic, show_optimistic,
           inflation_rate, show_real_values, updated_at
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, NOW())
         ON CONFLICT (user_id) DO UPDATE SET
           annual_return = EXCLUDED.annual_return,
           years = EXCLUDED.years,
           initial_amount = EXCLUDED.initial_amount,
           dividend_yield = EXCLUDED.dividend_yield,
           income_growth = EXCLUDED.income_growth,
           expense_growth = EXCLUDED.expense_growth,
           fi_target = EXCLUDED.fi_target,
           pessimistic_return = EXCLUDED.pessimistic_return,
           optimistic_return = EXCLUDED.optimistic_return,
           show_pessimistic = EXCLUDED.show_pessimistic,
           show_optimistic = EXCLUDED.show_optimistic,
           inflation_rate = EXCLUDED.inflation_rate,
           show_real_values = EXCLUDED.show_real_values,
           updated_at = NOW()",
    )
    .bind(user_id)
    .bind(settings.annual_return)
    .bind(settings.years)
    .bind(settings.initial_amount)
    .bind(settings.dividend_yield)
    .bind(settings.income_growth)
    .bind(settings.expense_growth)
    .bind(settings.fi_target)
    .bind(settings.pessimistic_return)
    .bind(settings.optimistic_return)
    .bind(settings.show_pessimistic)
    .bind(settings.show_optimistic)
    .bind(settings.inflation_rate)
    .bind(settings.show_real_values)
    .execute(db)
    .await?;
    Ok(())
}
