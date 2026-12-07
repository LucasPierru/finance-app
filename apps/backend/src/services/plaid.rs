//! Connecting banks and syncing their transactions through Plaid.

use std::collections::HashMap;

use axum::http::StatusCode;

use crate::crypto::encrypt_plaid_token;
use crate::error::{AppError, AppResult};
use crate::models::{
    BankAccount, BankConnectionState, BankTransaction, FinanceEntryType, LinkTokenResponse,
};
use crate::plaid::{
    normalize_country_code, PlaidAccount, PlaidClient, PlaidError, PlaidTransaction,
};
use crate::repositories::plaid::{self as plaid_repo, ItemSnapshot};
use crate::state::AppState;

fn client(state: &AppState) -> AppResult<&PlaidClient> {
    state
        .plaid
        .as_ref()
        .ok_or_else(|| AppError::internal("Plaid credentials are missing on the backend"))
}

/// Plaid refused the request: pass its explanation on as a 502 (a problem with an upstream service).
fn upstream(error: PlaidError) -> AppError {
    match error {
        PlaidError::Api { .. } => AppError::new(StatusCode::BAD_GATEWAY, error.to_string()),
        PlaidError::Transport(e) => AppError::Internal(e.into()),
    }
}

fn to_account(account: PlaidAccount) -> BankAccount {
    BankAccount {
        account_id: account.account_id,
        name: account.name,
        official_name: account.official_name,
        mask: account.mask,
        kind: account.kind,
        subtype: account.subtype,
        current_balance: account.balances.current,
        available_balance: account.balances.available,
        iso_currency_code: account.balances.iso_currency_code,
    }
}

fn to_transaction(tx: PlaidTransaction) -> BankTransaction {
    let pfc = tx.personal_finance_category;
    BankTransaction {
        transaction_id: tx.transaction_id,
        account_id: tx.account_id,
        date: tx.date,
        name: tx.name,
        merchant_name: tx.merchant_name,
        amount: tx.amount.abs(),
        iso_currency_code: tx.iso_currency_code,
        category: tx.category.unwrap_or_default(),
        pending: tx.pending,
        // Plaid amounts are positive for money out, negative for money in.
        flow: if tx.amount < 0.0 {
            FinanceEntryType::Income
        } else {
            FinanceEntryType::Expense
        },
        personal_finance_category: pfc.as_ref().map(|c| c.primary.clone()),
        personal_finance_category_detailed: pfc.map(|c| c.detailed),
        category_id: None,
        category_name: None,
        sub_category_id: None,
        sub_category_name: None,
        is_internal: false,
        // Decided by SQL when the transaction is read back, since it depends on other accounts.
        is_transfer: false,
    }
}

/// The changes since a cursor, with every page fetched.
#[derive(Default)]
struct SyncDelta {
    cursor: Option<String>,
    /// Added or modified transactions, by id (a later page wins).
    upserted: HashMap<String, BankTransaction>,
    removed: Vec<String>,
}

impl SyncDelta {
    /// Applies `next` on top of `self`.
    fn merge(mut self, next: SyncDelta) -> Self {
        for id in &next.removed {
            self.upserted.remove(id);
        }
        self.upserted.extend(next.upserted);
        self.removed.extend(next.removed);
        self.cursor = next.cursor.or(self.cursor);
        self
    }
}

async fn fetch_delta(
    plaid: &PlaidClient,
    access_token: &str,
    cursor: Option<String>,
) -> Result<SyncDelta, PlaidError> {
    let mut delta = SyncDelta {
        cursor,
        ..SyncDelta::default()
    };
    loop {
        let page = plaid
            .sync_transactions(access_token, delta.cursor.as_deref())
            .await?;
        for tx in page.added.into_iter().chain(page.modified) {
            delta
                .upserted
                .insert(tx.transaction_id.clone(), to_transaction(tx));
        }
        for removed in page.removed {
            delta.upserted.remove(&removed.transaction_id);
            delta.removed.push(removed.transaction_id);
        }
        delta.cursor = Some(page.next_cursor);
        if !page.has_more {
            return Ok(delta);
        }
    }
}

pub async fn connection_state(state: &AppState, user_id: &str) -> AppResult<BankConnectionState> {
    plaid_repo::connection_state(&state.db, user_id).await
}

/// A Link token to connect a new bank, or with `item_id`, to reconnect that one (update mode).
pub async fn create_link_token(
    state: &AppState,
    user_id: &str,
    country_code: Option<&str>,
    item_id: Option<&str>,
) -> AppResult<LinkTokenResponse> {
    let plaid = client(state)?;
    let country = normalize_country_code(country_code);
    let update_item = match item_id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => Some(
            plaid_repo::list_items(
                &state.db,
                user_id,
                &state.config.plaid_token_encryption_secret,
            )
            .await?
            .into_iter()
            .find(|item| item.item_id == id)
            .ok_or_else(|| AppError::not_found("Bank connection not found"))?,
        ),
        None => None,
    };
    let link_token = plaid
        .create_link_token(
            user_id,
            &country,
            update_item.as_ref().map(|item| item.access_token.as_str()),
        )
        .await
        .map_err(upstream)?;
    Ok(LinkTokenResponse { link_token })
}

/// Why one bank's sync failed.
enum ItemSyncError {
    Plaid(PlaidError),
    App(AppError),
}

impl From<PlaidError> for ItemSyncError {
    fn from(error: PlaidError) -> Self {
        Self::Plaid(error)
    }
}

impl From<AppError> for ItemSyncError {
    fn from(error: AppError) -> Self {
        Self::App(error)
    }
}

/// Finishes connecting a bank: exchanges Plaid Link's public token, then imports its full history.
pub async fn exchange_public_token(
    state: &AppState,
    user_id: &str,
    public_token: Option<String>,
    institution_name: Option<String>,
) -> AppResult<BankConnectionState> {
    let plaid = client(state)?;
    let public_token = super::required_text(public_token, "publicToken")?;
    let exchange = plaid
        .exchange_public_token(&public_token)
        .await
        .map_err(upstream)?;

    // Plaid often has only recent transactions ready on the first pass; a second pass from the
    // returned cursor picks up the rest of the history.
    let first = fetch_delta(plaid, &exchange.access_token, None)
        .await
        .map_err(upstream)?;
    let second = fetch_delta(plaid, &exchange.access_token, first.cursor.clone())
        .await
        .map_err(upstream)?;
    let delta = first.merge(second);
    let accounts: Vec<BankAccount> = plaid
        .account_balances(&exchange.access_token)
        .await
        .map_err(upstream)?
        .into_iter()
        .map(to_account)
        .collect();

    let transactions: Vec<BankTransaction> = delta.upserted.into_values().collect();
    let snapshot = ItemSnapshot {
        item_id: &exchange.item_id,
        encrypted_access_token: encrypt_plaid_token(
            &exchange.access_token,
            &state.config.plaid_token_encryption_secret,
        )?,
        institution_name: institution_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty()),
        cursor: delta.cursor.as_deref(),
        accounts: &accounts,
        transactions: &transactions,
        removed_transaction_ids: &delta.removed,
        prune_missing_transactions: true,
    };
    plaid_repo::save_snapshot(&state.db, user_id, &snapshot).await?;
    plaid_repo::connection_state(&state.db, user_id).await
}

/// Pulls new changes for every connected bank. One bank failing doesn't stop the others; its
/// error is reported in `syncErrors`. Fails only if every bank failed.
pub async fn sync_all(state: &AppState, user_id: &str) -> AppResult<BankConnectionState> {
    let plaid = client(state)?;
    let secret = &state.config.plaid_token_encryption_secret;
    let items = plaid_repo::list_items(&state.db, user_id, secret).await?;
    if items.is_empty() {
        return Err(AppError::bad_request("No bank account connected"));
    }

    let mut sync_errors = Vec::new();
    for item in &items {
        let result: Result<(), ItemSyncError> = async {
            let delta = fetch_delta(plaid, &item.access_token, item.cursor.clone()).await?;
            let accounts: Vec<BankAccount> = plaid
                .account_balances(&item.access_token)
                .await?
                .into_iter()
                .map(to_account)
                .collect();
            let transactions: Vec<BankTransaction> = delta.upserted.into_values().collect();
            let snapshot = ItemSnapshot {
                item_id: &item.item_id,
                encrypted_access_token: encrypt_plaid_token(&item.access_token, secret)
                    .map_err(AppError::from)?,
                institution_name: item.institution_name.as_deref(),
                cursor: delta.cursor.as_deref(),
                accounts: &accounts,
                transactions: &transactions,
                removed_transaction_ids: &delta.removed,
                prune_missing_transactions: false,
            };
            Ok(plaid_repo::save_snapshot(&state.db, user_id, &snapshot).await?)
        }
        .await;

        let bank = item.institution_name.as_deref().unwrap_or("A bank");
        match result {
            Ok(()) => {}
            Err(ItemSyncError::Plaid(error)) if error.is_login_required() => {
                tracing::warn!(item_id = %item.item_id, "Plaid sync skipped: {error}");
                plaid_repo::set_login_required(&state.db, user_id, &item.item_id).await?;
                sync_errors.push(format!(
                    "{bank} needs you to sign in again. Reconnect it in Settings."
                ));
            }
            Err(ItemSyncError::Plaid(PlaidError::Transport(error))) => {
                tracing::error!(item_id = %item.item_id, "Plaid request failed: {error:#}");
                sync_errors.push(format!("{bank}: couldn't reach Plaid. Try again later."));
            }
            Err(ItemSyncError::Plaid(error)) => {
                tracing::error!(item_id = %item.item_id, "Plaid sync skipped: {error}");
                sync_errors.push(format!("{bank}: {error}"));
            }
            Err(ItemSyncError::App(AppError::Status(_, message))) => {
                tracing::error!(item_id = %item.item_id, "sync failed: {message}");
                sync_errors.push(format!("{bank}: {message}"));
            }
            Err(ItemSyncError::App(AppError::Internal(error))) => {
                tracing::error!(item_id = %item.item_id, "sync failed: {error:#}");
                sync_errors.push(format!("{bank}: internal error"));
            }
        }
    }

    if sync_errors.len() == items.len() {
        return Err(AppError::new(
            StatusCode::BAD_GATEWAY,
            sync_errors.join(" "),
        ));
    }

    let mut connection = plaid_repo::connection_state(&state.db, user_id).await?;
    if !sync_errors.is_empty() {
        connection.sync_errors = Some(sync_errors);
    }
    Ok(connection)
}

/// True when Plaid no longer knows the connection, so there is nothing left to revoke.
fn already_removed(error: &PlaidError) -> bool {
    matches!(
        error,
        PlaidError::Api { error_code, .. }
            if error_code == "ITEM_NOT_FOUND" || error_code == "INVALID_ACCESS_TOKEN"
    )
}

/// Disconnects one bank (`item_id`) or all of them: revokes each at Plaid, then deletes its
/// accounts and synced transactions. A bank is only deleted here once Plaid has revoked it, so a
/// failure leaves it connected and the user can try again.
pub async fn disconnect(state: &AppState, user_id: &str, item_id: Option<&str>) -> AppResult<()> {
    let items = plaid_repo::list_items(
        &state.db,
        user_id,
        &state.config.plaid_token_encryption_secret,
    )
    .await?;
    for item in items
        .iter()
        .filter(|item| item_id.is_none_or(|id| item.item_id == id))
    {
        match client(state)?.remove_item(&item.access_token).await {
            Ok(()) => {}
            Err(error) if already_removed(&error) => {}
            Err(error) => return Err(upstream(error)),
        }
        plaid_repo::disconnect(&state.db, user_id, Some(&item.item_id)).await?;
    }
    if item_id.is_none() {
        // Also clears synced transactions whose bank is already gone.
        plaid_repo::disconnect(&state.db, user_id, None).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tx(id: &str) -> BankTransaction {
        to_transaction(PlaidTransaction {
            transaction_id: id.into(),
            account_id: "a".into(),
            date: "2026-01-01".into(),
            name: "n".into(),
            merchant_name: None,
            amount: -10.0,
            iso_currency_code: None,
            category: None,
            pending: false,
            personal_finance_category: None,
        })
    }

    #[test]
    fn negative_plaid_amounts_are_income() {
        let t = tx("1");
        assert_eq!(t.flow, FinanceEntryType::Income);
        assert_eq!(t.amount, 10.0);
    }

    #[test]
    fn merging_deltas_applies_removals_and_keeps_latest_cursor() {
        let first = SyncDelta {
            cursor: Some("c1".into()),
            upserted: [("1".to_string(), tx("1")), ("2".to_string(), tx("2"))].into(),
            removed: vec![],
        };
        let second = SyncDelta {
            cursor: Some("c2".into()),
            upserted: HashMap::new(),
            removed: vec!["1".into()],
        };
        let merged = first.merge(second);
        assert_eq!(merged.cursor.as_deref(), Some("c2"));
        assert!(merged.upserted.contains_key("2"));
        assert!(!merged.upserted.contains_key("1"));
    }

    fn api_error(code: &str) -> PlaidError {
        PlaidError::Api {
            error_type: "ITEM_ERROR".into(),
            error_code: code.into(),
            error_message: "test".into(),
        }
    }

    #[test]
    fn a_bank_plaid_no_longer_knows_counts_as_removed() {
        assert!(already_removed(&api_error("ITEM_NOT_FOUND")));
        assert!(already_removed(&api_error("INVALID_ACCESS_TOKEN")));
        assert!(!already_removed(&api_error("INTERNAL_SERVER_ERROR")));
        assert!(!already_removed(&api_error("RATE_LIMIT_EXCEEDED")));
    }
}
