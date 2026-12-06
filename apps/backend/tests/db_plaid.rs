//! Bank sync storage against a real database, with fake Plaid data.
//!
//! Runs only when `TEST_DATABASE_URL` points at a database loaded with `sql/schema.sql` and
//! `sql/seed-categories.sql` (never your real one: it creates and deletes rows). Otherwise skipped.
//!
//! ```bash
//! TEST_DATABASE_URL=postgres://postgres:postgres@localhost:5433/finance_app_test cargo test --test db_plaid
//! ```
#![allow(clippy::unwrap_used)]

use finance_backend::crypto::encrypt_plaid_token;
use finance_backend::models::{BankAccount, BankTransaction, FinanceEntryType};
use finance_backend::repositories::plaid::{self as repo, ItemSnapshot};
use finance_backend::repositories::transactions::{self, TransactionOverride};
use finance_backend::repositories::{categories, users};
use sqlx::PgPool;

async fn test_db() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    Some(PgPool::connect(&url).await.unwrap())
}

fn account(id: &str) -> BankAccount {
    BankAccount {
        account_id: id.into(),
        name: format!("Account {id}"),
        official_name: None,
        mask: Some("1234".into()),
        kind: "depository".into(),
        subtype: Some("checking".into()),
        current_balance: Some(1234.56),
        available_balance: None,
        iso_currency_code: Some("USD".into()),
    }
}

fn tx(
    id: &str,
    account_id: &str,
    name: &str,
    amount: f64,
    flow: FinanceEntryType,
    pfc: Option<(&str, &str)>,
) -> BankTransaction {
    BankTransaction {
        transaction_id: id.into(),
        account_id: account_id.into(),
        date: "2026-11-05".into(),
        name: name.into(),
        merchant_name: None,
        amount,
        iso_currency_code: Some("USD".into()),
        category: vec!["Food and Drink".into(), "Coffee".into()],
        pending: false,
        flow,
        personal_finance_category: pfc.map(|p| p.0.into()),
        personal_finance_category_detailed: pfc.map(|p| p.1.into()),
        category_id: None,
        category_name: None,
        sub_category_id: None,
        sub_category_name: None,
        is_internal: false,
    }
}

fn find<'a>(txs: &'a [BankTransaction], id: &str) -> Option<&'a BankTransaction> {
    txs.iter().find(|t| t.transaction_id == id)
}

#[tokio::test]
async fn connects_syncs_and_disconnects_a_bank() {
    let Some(db) = test_db().await else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };

    let run = uuid::Uuid::new_v4().simple().to_string();
    let id = |name: &str| format!("{name}-{run}");
    let user = users::find_or_create_by_email(&db, &format!("plaid-{run}@example.com"))
        .await
        .unwrap();
    let secret = "test-encryption-secret";

    // ── First connection: full import, prune anything else ──
    let accounts = vec![account(&id("acc1")), account(&id("acc2"))];
    let first = vec![
        tx(
            &id("t1"),
            &id("acc1"),
            "Starbucks",
            5.25,
            FinanceEntryType::Expense,
            Some(("FOOD_AND_DRINK", "FOOD_AND_DRINK_COFFEE")),
        ),
        tx(
            &id("t2"),
            &id("acc1"),
            "Payroll",
            2000.0,
            FinanceEntryType::Income,
            None,
        ),
        tx(
            &id("t3"),
            &id("acc2"),
            "Card",
            100.0,
            FinanceEntryType::Expense,
            Some(("TRANSFER_OUT", "TRANSFER_OUT_CREDIT_CARD_PAYMENT")),
        ),
    ];
    let item_id = id("item");
    repo::save_snapshot(
        &db,
        &user.id,
        &ItemSnapshot {
            item_id: &item_id,
            encrypted_access_token: encrypt_plaid_token("access-sandbox-xyz", secret).unwrap(),
            institution_name: Some("Test Bank"),
            cursor: Some("cursor-1"),
            accounts: &accounts,
            transactions: &first,
            removed_transaction_ids: &[],
            prune_missing_transactions: true,
        },
    )
    .await
    .unwrap();

    let state = repo::connection_state(&db, &user.id).await.unwrap();
    assert!(state.connected);
    assert_eq!(state.institution_name.as_deref(), Some("Test Bank"));
    assert_eq!(state.connections.len(), 1);
    assert_eq!(state.accounts.len(), 2);
    assert_eq!(state.accounts[0].current_balance, Some(1234.56));
    assert!(state.last_sync_at.is_some());
    assert_eq!(state.recent_transactions.len(), 3);

    let t1 = find(&state.recent_transactions, &id("t1")).unwrap();
    assert_eq!(
        t1.category_name.as_deref(),
        Some("Food"),
        "auto-categorized from Plaid's category"
    );
    assert_eq!(t1.category, vec!["Food and Drink", "Coffee"]);
    assert_eq!(t1.amount, 5.25);
    assert_eq!(t1.date, "2026-11-05");
    let t3 = find(&state.recent_transactions, &id("t3")).unwrap();
    assert_eq!(
        t3.category_id, None,
        "credit card payments are never auto-categorized"
    );

    // The stored token is encrypted and decrypts back.
    let items = repo::list_items(&db, &user.id, secret).await.unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].access_token, "access-sandbox-xyz");
    assert_eq!(items[0].cursor.as_deref(), Some("cursor-1"));
    let stored: String =
        sqlx::query_scalar("SELECT access_token FROM plaid_items WHERE item_id = $1")
            .bind(&item_id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(stored.starts_with("enc:v2:"));

    // ── The user re-categorizes t1; a later sync must keep that choice ──
    let shopping = categories::find_by_name(&db, &user.id, "Shopping", FinanceEntryType::Expense)
        .await
        .unwrap()
        .unwrap();
    let change = TransactionOverride {
        category_id: Some(shopping.id.clone()),
        sub_category_id: None,
        flow: None,
        is_internal: None,
    };
    transactions::update_override(&db, &user.id, &id("t1"), &change)
        .await
        .unwrap();

    // ── Incremental sync: t1 modified, t2 removed, t4 added, acc2 closed ──
    let mut modified_t1 = first[0].clone();
    modified_t1.name = "Starbucks Reserve".into();
    let second = vec![
        modified_t1,
        tx(
            &id("t4"),
            &id("acc1"),
            "Bakery",
            7.0,
            FinanceEntryType::Expense,
            None,
        ),
    ];
    repo::save_snapshot(
        &db,
        &user.id,
        &ItemSnapshot {
            item_id: &item_id,
            encrypted_access_token: encrypt_plaid_token("access-sandbox-xyz", secret).unwrap(),
            institution_name: Some("Test Bank"),
            cursor: Some("cursor-2"),
            accounts: &accounts[..1],
            transactions: &second,
            removed_transaction_ids: &[id("t2")],
            prune_missing_transactions: false,
        },
    )
    .await
    .unwrap();

    let state = repo::connection_state(&db, &user.id).await.unwrap();
    assert_eq!(state.accounts.len(), 1, "closed account removed");
    let t1 = find(&state.recent_transactions, &id("t1")).unwrap();
    assert_eq!(t1.name, "Starbucks Reserve", "Plaid's changes applied");
    assert_eq!(
        t1.category_name.as_deref(),
        Some("Shopping"),
        "user's category kept"
    );
    assert!(
        find(&state.recent_transactions, &id("t2")).is_none(),
        "removed transaction deleted"
    );
    assert!(
        find(&state.recent_transactions, &id("t3")).is_some(),
        "not pruned on incremental sync"
    );
    assert!(find(&state.recent_transactions, &id("t4")).is_some());
    assert_eq!(
        repo::list_items(&db, &user.id, secret).await.unwrap()[0]
            .cursor
            .as_deref(),
        Some("cursor-2")
    );

    // ── Disconnect removes the bank and its synced transactions ──
    repo::disconnect(&db, &user.id, Some(&item_id))
        .await
        .unwrap();
    let state = repo::connection_state(&db, &user.id).await.unwrap();
    assert!(!state.connected);
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions WHERE user_id = $1 AND account_id = $2",
    )
    .bind(&user.id)
    .bind(id("acc1"))
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(left, 0);

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&user.id)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn auto_categorizing_never_uses_another_users_categories() {
    let Some(db) = test_db().await else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };

    let run = uuid::Uuid::new_v4().simple().to_string();
    let id = |name: &str| format!("{name}-{run}");
    let user = users::find_or_create_by_email(&db, &format!("plaid-own-{run}@example.com"))
        .await
        .unwrap();
    let other = users::find_or_create_by_email(&db, &format!("plaid-other-{run}@example.com"))
        .await
        .unwrap();
    let private_category = |owner: &str, kind: &str, name: &str, keyword: &str| {
        sqlx::query(
            "INSERT INTO categories (id, user_id, type, name, keywords) VALUES ($1, $2, $3, $4, ARRAY[$5])",
        )
        .bind(id(name))
        .bind(owner.to_string())
        .bind(kind.to_string())
        .bind(name.to_string())
        .bind(keyword.to_string())
    };
    // Matches only through the other user's category: must stay uncategorized.
    private_category(&other.id, "expense", "Grooming", "zebra grooming")
        .execute(&db)
        .await
        .unwrap();
    // Matches both the default "Salary" (keyword "payroll") and the user's own category, which
    // wins; the other user's identical category must be ignored.
    private_category(&user.id, "income", "Day Job", "payroll")
        .execute(&db)
        .await
        .unwrap();
    private_category(&other.id, "income", "Aaa Other Job", "payroll")
        .execute(&db)
        .await
        .unwrap();

    let accounts = vec![account(&id("acc"))];
    let transactions = vec![
        tx(
            &id("groom"),
            &id("acc"),
            "Zebra Grooming Co",
            40.0,
            FinanceEntryType::Expense,
            None,
        ),
        tx(
            &id("pay"),
            &id("acc"),
            "ACME PAYROLL",
            2000.0,
            FinanceEntryType::Income,
            None,
        ),
    ];
    repo::save_snapshot(
        &db,
        &user.id,
        &ItemSnapshot {
            item_id: &id("item"),
            encrypted_access_token: encrypt_plaid_token("access-sandbox-xyz", "secret").unwrap(),
            institution_name: Some("Test Bank"),
            cursor: None,
            accounts: &accounts,
            transactions: &transactions,
            removed_transaction_ids: &[],
            prune_missing_transactions: true,
        },
    )
    .await
    .unwrap();

    let state = repo::connection_state(&db, &user.id).await.unwrap();
    let groom = find(&state.recent_transactions, &id("groom")).unwrap();
    assert_eq!(groom.category_id, None, "another user's category was used");
    let pay = find(&state.recent_transactions, &id("pay")).unwrap();
    assert_eq!(pay.category_name.as_deref(), Some("Day Job"));

    repo::disconnect(&db, &user.id, None).await.unwrap();
    for owner in [&user.id, &other.id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(owner)
            .execute(&db)
            .await
            .unwrap();
    }
}
