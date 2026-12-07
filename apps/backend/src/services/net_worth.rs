//! Net worth (FIN-FR-50 to FIN-FR-52): what the user owns minus what they owe, from bank
//! balances and manual items, today and day by day.

use chrono::{Days, Local, NaiveDate};

use crate::error::{AppError, AppResult};
use crate::models::{ManualAsset, ManualAssetBody, NetWorth};
use crate::repositories::net_worth::{self, ManualInput};
use crate::state::AppState;

/// How far back the history goes: `month` (30 days), `year` (365 days) or `all`.
fn range_start(range: Option<&str>, today: NaiveDate) -> AppResult<NaiveDate> {
    let days = match range.unwrap_or("year") {
        "month" => 30,
        "year" => 365,
        // Earlier than any data (Postgres can't store NaiveDate::MIN); the history starts at the
        // first day that has some.
        "all" => return Ok(NaiveDate::from_ymd_opt(1900, 1, 1).unwrap_or(today)),
        _ => return Err(AppError::bad_request("range must be month, year or all")),
    };
    Ok(today.checked_sub_days(Days::new(days)).unwrap_or(today))
}

pub async fn get(state: &AppState, user_id: &str, range: Option<&str>) -> AppResult<NetWorth> {
    let from = range_start(range, Local::now().date_naive())?;
    let (accounts, manual, history) = tokio::try_join!(
        net_worth::accounts(&state.db, user_id),
        net_worth::list_manual(&state.db, user_id),
        net_worth::history(&state.db, user_id, from),
    )?;
    // fold from 0.0: an empty f64 sum is -0.0.
    let owned = |debt: bool| -> f64 {
        accounts
            .iter()
            .filter(|a| a.is_debt == debt)
            .map(|a| a.balance)
            .fold(0.0, |sum, v| sum + v)
            + manual
                .iter()
                .filter(|m| m.is_debt == debt)
                .map(|m| m.value)
                .fold(0.0, |sum, v| sum + v)
    };
    let assets = owned(false);
    let debts = owned(true);
    Ok(NetWorth {
        total: assets - debts,
        assets,
        debts,
        accounts,
        manual,
        history,
    })
}

fn validate(body: &ManualAssetBody) -> AppResult<ManualInput<'_>> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(AppError::bad_request("Give it a name."));
    }
    if name.chars().count() > 120 {
        return Err(AppError::bad_request(
            "The name is too long (120 characters at most).",
        ));
    }
    let value = match body.value {
        Some(v) if (0.0..1e12).contains(&v) => v,
        _ => return Err(AppError::bad_request("Enter a value of 0 or more.")),
    };
    let today = Local::now().date_naive();
    let value_date = match body.value_date.as_deref().map(str::trim) {
        None | Some("") => today,
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map_err(|_| AppError::bad_request("The date must look like 2026-12-31."))?,
    };
    if value_date > today {
        return Err(AppError::bad_request("The date can't be in the future."));
    }
    Ok(ManualInput {
        name,
        is_debt: body.is_debt,
        value,
        value_date,
    })
}

pub async fn create_manual(
    state: &AppState,
    user_id: &str,
    body: ManualAssetBody,
) -> AppResult<ManualAsset> {
    net_worth::create_manual(&state.db, user_id, validate(&body)?).await
}

pub async fn update_manual(
    state: &AppState,
    user_id: &str,
    id: &str,
    body: ManualAssetBody,
) -> AppResult<ManualAsset> {
    net_worth::update_manual(&state.db, user_id, id, validate(&body)?).await
}

pub async fn delete_manual(state: &AppState, user_id: &str, id: &str) -> AppResult<()> {
    net_worth::delete_manual(&state.db, user_id, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(name: &str, value: Option<f64>, date: Option<&str>) -> ManualAssetBody {
        ManualAssetBody {
            name: name.into(),
            is_debt: false,
            value,
            value_date: date.map(Into::into),
        }
    }

    #[test]
    fn ranges() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 6).unwrap();
        assert_eq!(
            range_start(Some("month"), today).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 6).unwrap()
        );
        assert_eq!(
            range_start(None, today).unwrap(),
            NaiveDate::from_ymd_opt(2025, 12, 6).unwrap()
        );
        assert_eq!(
            range_start(Some("all"), today).unwrap(),
            NaiveDate::from_ymd_opt(1900, 1, 1).unwrap()
        );
        assert!(range_start(Some("week"), today).is_err());
    }

    #[test]
    fn manual_items_are_checked() {
        assert!(validate(&body("Car", Some(12000.0), Some("2026-01-15"))).is_ok());
        assert!(validate(&body("  ", Some(1.0), None)).is_err());
        assert!(validate(&body("Car", None, None)).is_err());
        assert!(validate(&body("Car", Some(-1.0), None)).is_err());
        assert!(validate(&body("Car", Some(f64::NAN), None)).is_err());
        assert!(validate(&body("Car", Some(1.0), Some("15/01/2026"))).is_err());
        assert!(validate(&body("Car", Some(1.0), Some("2999-01-01"))).is_err());
        assert_eq!(
            validate(&body(" Car ", Some(1.0), None)).unwrap().name,
            "Car"
        );
    }
}
