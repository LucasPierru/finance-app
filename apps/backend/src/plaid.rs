//! A small client for the Plaid endpoints this app uses.
//!
//! Plaid has no official Rust SDK, so this calls its REST API directly:
//! <https://plaid.com/docs/api/>. Only the fields the app reads are declared; serde ignores the rest.

use std::fmt;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::PlaidConfig;

const SYNC_PAGE_SIZE: u32 = 100;

/// Days of transaction history requested when a bank is connected: Plaid's maximum (24 months).
/// Without it Plaid returns 90 days. It only applies to connections made after it was set.
const HISTORY_DAYS: u32 = 730;

/// Country codes accepted by Plaid Link.
const COUNTRY_CODES: &[&str] = &[
    "US", "GB", "ES", "NL", "FR", "IE", "CA", "DE", "IT", "PL", "DK", "NO", "SE", "EE", "LT", "LV",
    "PT", "BE", "AT", "FI",
];

/// Upper-cases a country code and falls back to `US` when Plaid doesn't support it.
pub fn normalize_country_code(value: Option<&str>) -> String {
    value
        .map(|v| v.trim().to_uppercase())
        .filter(|v| COUNTRY_CODES.contains(&v.as_str()))
        .unwrap_or_else(|| "US".to_string())
}

#[derive(Debug)]
pub enum PlaidError {
    /// Plaid answered with an error object (bad token, item needs re-login, ...).
    Api {
        error_type: String,
        error_code: String,
        error_message: String,
    },
    /// The request didn't get a usable answer (network, timeout, unexpected body).
    Transport(reqwest::Error),
}

impl fmt::Display for PlaidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Api {
                error_type,
                error_code,
                error_message,
            } => {
                write!(f, "[{error_type}/{error_code}] {error_message}")
            }
            Self::Transport(error) => write!(f, "Plaid request failed: {error}"),
        }
    }
}

impl std::error::Error for PlaidError {}

impl PlaidError {
    /// The bank wants the user to sign in again (changed password, new MFA, expired consent...).
    pub fn is_login_required(&self) -> bool {
        matches!(self, Self::Api { error_code, .. } if error_code == "ITEM_LOGIN_REQUIRED")
    }
}

impl From<reqwest::Error> for PlaidError {
    fn from(error: reqwest::Error) -> Self {
        Self::Transport(error)
    }
}

#[derive(Debug, Deserialize)]
struct ApiErrorBody {
    error_type: String,
    error_code: String,
    error_message: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaidBalances {
    pub current: Option<f64>,
    pub available: Option<f64>,
    pub iso_currency_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaidAccount {
    pub account_id: String,
    pub name: String,
    pub official_name: Option<String>,
    pub mask: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub subtype: Option<String>,
    pub balances: PlaidBalances,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PersonalFinanceCategory {
    pub primary: String,
    pub detailed: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlaidTransaction {
    pub transaction_id: String,
    pub account_id: String,
    pub date: String,
    pub name: String,
    pub merchant_name: Option<String>,
    /// Positive for money leaving the account, negative for money coming in.
    pub amount: f64,
    pub iso_currency_code: Option<String>,
    pub category: Option<Vec<String>>,
    pub pending: bool,
    pub personal_finance_category: Option<PersonalFinanceCategory>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemovedTransaction {
    pub transaction_id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SyncPage {
    pub added: Vec<PlaidTransaction>,
    pub modified: Vec<PlaidTransaction>,
    pub removed: Vec<RemovedTransaction>,
    pub next_cursor: String,
    pub has_more: bool,
}

#[derive(Debug, Deserialize)]
pub struct TokenExchange {
    pub access_token: String,
    pub item_id: String,
}

#[derive(Clone)]
pub struct PlaidClient {
    http: reqwest::Client,
    base_url: &'static str,
    client_id: String,
    secret: String,
}

impl PlaidClient {
    pub fn new(config: &PlaidConfig) -> anyhow::Result<Self> {
        let base_url = match config.env.as_str() {
            "production" => "https://production.plaid.com",
            "development" => "https://development.plaid.com",
            _ => "https://sandbox.plaid.com",
        };
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()?,
            base_url,
            client_id: config.client_id.clone(),
            secret: config.secret.clone(),
        })
    }

    async fn post<B: Serialize, R: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<R, PlaidError> {
        let response = self
            .http
            .post(format!("{}{path}", self.base_url))
            .header("PLAID-CLIENT-ID", &self.client_id)
            .header("PLAID-SECRET", &self.secret)
            .json(body)
            .send()
            .await?;

        if response.status().is_success() {
            return Ok(response.json().await?);
        }

        let status = response.status();
        match response.json::<ApiErrorBody>().await {
            Ok(body) => Err(PlaidError::Api {
                error_type: body.error_type,
                error_code: body.error_code,
                error_message: body.error_message,
            }),
            Err(_) => Err(PlaidError::Api {
                error_type: "API_ERROR".into(),
                error_code: status.as_u16().to_string(),
                error_message: format!("Plaid returned HTTP {status}"),
            }),
        }
    }

    /// A Link token to connect a new bank, or, given the access token of a connected one, to have
    /// the user sign in to it again (update mode: <https://plaid.com/docs/link/update-mode/>).
    pub async fn create_link_token(
        &self,
        user_id: &str,
        country_code: &str,
        update_access_token: Option<&str>,
    ) -> Result<String, PlaidError> {
        #[derive(Deserialize)]
        struct Response {
            link_token: String,
        }
        let mut body = json!({
            "user": { "client_user_id": user_id },
            "client_name": "WealthFlow",
            "language": "en",
            "country_codes": [country_code],
        });
        match update_access_token {
            // Update mode: the item's products are kept, so none are requested.
            Some(access_token) => body["access_token"] = json!(access_token),
            None => {
                body["products"] = json!(["transactions"]);
                body["transactions"] = json!({ "days_requested": HISTORY_DAYS });
            }
        }
        let response: Response = self.post("/link/token/create", &body).await?;
        Ok(response.link_token)
    }

    pub async fn exchange_public_token(
        &self,
        public_token: &str,
    ) -> Result<TokenExchange, PlaidError> {
        self.post(
            "/item/public_token/exchange",
            &json!({ "public_token": public_token }),
        )
        .await
    }

    pub async fn sync_transactions(
        &self,
        access_token: &str,
        cursor: Option<&str>,
    ) -> Result<SyncPage, PlaidError> {
        let mut body = json!({
            "access_token": access_token,
            "count": SYNC_PAGE_SIZE,
            "options": { "include_personal_finance_category": true },
        });
        if let Some(cursor) = cursor {
            body["cursor"] = json!(cursor);
        }
        self.post("/transactions/sync", &body).await
    }

    /// Revokes the access token: Plaid stops syncing (and billing) this bank connection.
    pub async fn remove_item(&self, access_token: &str) -> Result<(), PlaidError> {
        let _: serde_json::Value = self
            .post("/item/remove", &json!({ "access_token": access_token }))
            .await?;
        Ok(())
    }

    pub async fn account_balances(
        &self,
        access_token: &str,
    ) -> Result<Vec<PlaidAccount>, PlaidError> {
        #[derive(Deserialize)]
        struct Response {
            accounts: Vec<PlaidAccount>,
        }
        let response: Response = self
            .post(
                "/accounts/balance/get",
                &json!({ "access_token": access_token }),
            )
            .await?;
        Ok(response.accounts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_a_bank_that_needs_a_new_sign_in() {
        let error = |code: &str| PlaidError::Api {
            error_type: "ITEM_ERROR".into(),
            error_code: code.into(),
            error_message: "m".into(),
        };
        assert!(error("ITEM_LOGIN_REQUIRED").is_login_required());
        assert!(!error("INVALID_ACCESS_TOKEN").is_login_required());
    }

    #[test]
    fn normalizes_country_codes() {
        assert_eq!(normalize_country_code(Some(" fr ")), "FR");
        assert_eq!(normalize_country_code(Some("XX")), "US");
        assert_eq!(normalize_country_code(None), "US");
    }

    #[test]
    fn parses_a_sync_page() {
        let page: SyncPage = serde_json::from_value(json!({
            "added": [{
                "transaction_id": "t1", "account_id": "a1", "date": "2026-01-05", "name": "Coffee",
                "merchant_name": null, "amount": 4.5, "iso_currency_code": "USD", "category": null,
                "pending": false, "personal_finance_category": { "primary": "FOOD_AND_DRINK", "detailed": "FOOD_AND_DRINK_COFFEE", "confidence_level": "HIGH" },
                "unknown_extra_field": 1
            }],
            "modified": [], "removed": [{ "transaction_id": "t0" }],
            "next_cursor": "c2", "has_more": false, "request_id": "r"
        }))
        .unwrap();
        assert_eq!(page.added[0].amount, 4.5);
        assert_eq!(page.removed[0].transaction_id, "t0");
    }
}
