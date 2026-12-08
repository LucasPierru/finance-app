//! SQL queries. Each function takes the pool (`&PgPool`) or, when it must run inside a
//! transaction, any executor (`impl PgExecutor`), so callers can pass `&mut *tx`.
//!
//! NUMERIC columns are cast to `float8` in SELECTs so they decode straight into `f64`,
//! and dates are formatted with `TO_CHAR` so no timezone conversion can shift them.

pub mod auth;
pub mod budget_plans;
pub mod categories;
pub mod category_rules;
pub mod entries;
pub mod goals;
pub mod net_worth;
pub mod plaid;
pub mod settings;
pub mod transactions;
pub mod users;

use chrono::{DateTime, SecondsFormat, Utc};

/// Formats a timestamp like JavaScript's `toISOString()`: `2026-01-05T10:20:30.123Z`.
pub fn to_iso(timestamp: DateTime<Utc>) -> String {
    timestamp.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Treats empty strings from the database as missing.
pub fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.is_empty())
}
