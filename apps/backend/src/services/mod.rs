//! Business rules: input validation and orchestration of repository calls.

pub mod auth;
pub mod budgets;
pub mod finance;
pub mod goals;
pub mod net_worth;
pub mod plaid;
pub mod transactions;

use crate::error::{AppError, AppResult};

/// Trims a required text field; missing or blank is a 400 naming the field.
pub fn required_text(value: Option<String>, field: &str) -> AppResult<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| AppError::bad_request(format!("{field} is required")))
}

/// Trims an optional text field; present but blank is a 400.
pub fn optional_text(value: Option<String>, field: &str) -> AppResult<Option<String>> {
    match value.map(|v| v.trim().to_string()) {
        Some(v) if v.is_empty() => Err(AppError::bad_request(format!("{field} must not be empty"))),
        other => Ok(other),
    }
}

/// A required finite number.
pub fn required_number(value: Option<f64>, field: &str) -> AppResult<f64> {
    match value {
        Some(n) if n.is_finite() => Ok(n),
        Some(_) => Err(AppError::bad_request(format!("{field} must be a number"))),
        None => Err(AppError::bad_request(format!("{field} is required"))),
    }
}

/// `YYYY-MM` strings compare correctly as text.
pub fn is_month_key(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7
        && bytes[4] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_text_and_numbers() {
        assert_eq!(required_text(Some("  a ".into()), "x").unwrap(), "a");
        assert!(required_text(Some("  ".into()), "x").is_err());
        assert!(required_text(None, "x").is_err());
        assert_eq!(optional_text(None, "x").unwrap(), None);
        assert!(optional_text(Some(" ".into()), "x").is_err());
        assert!(required_number(Some(f64::NAN), "x").is_err());
        assert_eq!(required_number(Some(2.5), "x").unwrap(), 2.5);
    }

    #[test]
    fn recognizes_month_keys() {
        assert!(is_month_key("2026-01"));
        assert!(!is_month_key("2026-1"));
        assert!(!is_month_key("2026/01"));
        assert!(!is_month_key("abcd-ef"));
    }
}
