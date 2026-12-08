//! Bank sync storage against a real database, with fake Plaid data.
//!
//! Runs only when `TEST_DATABASE_URL` points at a scratch database, empty or not (never your real
//! one: it creates and deletes rows); the migrations are applied first. Otherwise skipped.
//!
//! ```bash
//! TEST_DATABASE_URL=postgres://postgres:postgres@localhost:5433/finance_app_test cargo test --test db_plaid
//! ```
#![allow(clippy::unwrap_used)]

use finance_backend::crypto::encrypt_plaid_token;
use finance_backend::models::{BankAccount, BankTransaction, FinanceEntryType, TransactionFilters};
use finance_backend::repositories::plaid::{self as repo, ItemSnapshot};
use finance_backend::repositories::transactions::{self, TransactionOverride};
use finance_backend::repositories::{categories, category_rules, net_worth, users};
use sqlx::PgPool;

async fn test_db() -> Option<PgPool> {
    let url = std::env::var("TEST_DATABASE_URL").ok()?;
    let db = PgPool::connect(&url).await.unwrap();
    finance_backend::db::migrate(&db).await.unwrap();
    Some(db)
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
        is_transfer: false,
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

    // ── Each sync records today's balance; a closed account's history goes with it ──
    let today = chrono::Local::now().date_naive();
    let history = net_worth::history(&db, &user.id, today - chrono::Days::new(7))
        .await
        .unwrap();
    let last = history.last().unwrap();
    assert_eq!(last.assets, 1234.56, "only the open account counts");
    assert_eq!(last.total, 1234.56);
    assert_eq!(net_worth::accounts(&db, &user.id).await.unwrap().len(), 1);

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
    let balances: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM account_balances WHERE user_id = $1")
            .bind(&user.id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(balances, 0, "the bank's balance history is deleted with it");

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

#[tokio::test]
async fn card_and_loan_payments_are_not_counted_twice() {
    let Some(db) = test_db().await else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };

    let run = uuid::Uuid::new_v4().simple().to_string();
    let id = |name: &str| format!("{name}-{run}");
    let user = users::find_or_create_by_email(&db, &format!("transfers-{run}@example.com"))
        .await
        .unwrap();
    let typed = |name: &str, kind: &str, subtype: &str| BankAccount {
        kind: kind.into(),
        subtype: Some(subtype.into()),
        ..account(&id(name))
    };
    let accounts = vec![
        account(&id("checking")),
        typed("card", "credit", "credit card"),
        typed("loan", "loan", "student"),
    ];
    let card_payment = Some(("LOAN_PAYMENTS", "LOAN_PAYMENTS_CREDIT_CARD_PAYMENT"));
    let loan_payment = Some(("LOAN_PAYMENTS", "LOAN_PAYMENTS_OTHER_PAYMENT"));
    let (income, expense) = (FinanceEntryType::Income, FinanceEntryType::Expense);
    let (checking, card, loan) = (id("checking"), id("card"), id("loan"));
    let transactions = vec![
        // Spending on the card: counted.
        tx(
            &id("purchase"),
            &card,
            "Grocery store",
            100.0,
            expense,
            Some(("FOOD_AND_DRINK", "FOOD_AND_DRINK_GROCERIES")),
        ),
        // Paying it from checking, and the payment arriving on the card: neither is counted.
        tx(
            &id("paid"),
            &checking,
            "Payment /Visa",
            100.0,
            expense,
            card_payment,
        ),
        tx(
            &id("received"),
            &card,
            "PAIEMENT REÇU - MERCI",
            100.0,
            income,
            card_payment,
        ),
        // Paying a card that isn't connected: the only record of that spending, so counted.
        tx(
            &id("unmatched"),
            &checking,
            "Payment /American Express",
            250.0,
            expense,
            card_payment,
        ),
        // A refund on the card: still income.
        tx(
            &id("refund"),
            &card,
            "Store refund",
            20.0,
            income,
            Some((
                "GENERAL_MERCHANDISE",
                "GENERAL_MERCHANDISE_OTHER_GENERAL_MERCHANDISE",
            )),
        ),
        // A loan payment counts once, as an expense from checking; the loan account's side doesn't.
        tx(
            &id("loan-paid"),
            &checking,
            "Loan Payment",
            500.0,
            expense,
            loan_payment,
        ),
        tx(
            &id("loan-received"),
            &loan,
            "Payment:500.00$",
            500.0,
            income,
            loan_payment,
        ),
        tx(
            &id("loan-interest"),
            &loan,
            "Capital increase",
            9.99,
            expense,
            loan_payment,
        ),
        // Real income.
        tx(
            &id("salary"),
            &checking,
            "Payroll",
            3000.0,
            income,
            Some(("INCOME", "INCOME_WAGES")),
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
    let is_transfer = |name: &str| {
        find(&state.recent_transactions, &id(name))
            .unwrap()
            .is_transfer
    };
    for name in ["paid", "received", "loan-received", "loan-interest"] {
        assert!(is_transfer(name), "{name} should be a transfer");
    }
    for name in ["purchase", "unmatched", "refund", "loan-paid", "salary"] {
        assert!(!is_transfer(name), "{name} should count");
    }

    let filters = TransactionFilters {
        month: Some("2026-11".into()),
        ..Default::default()
    };
    let summary = transactions::summary(&db, &user.id, &filters)
        .await
        .unwrap();
    assert_eq!(summary.total_income, 3020.0, "salary + refund");
    assert_eq!(
        summary.total_expenses, 850.0,
        "purchase + unmatched card payment + loan payment"
    );
    assert_eq!(summary.transfer_count, 4);

    // The "counted" filter lists exactly what the totals add up...
    let counted = TransactionFilters {
        counted: Some(true),
        ..filters.clone()
    };
    let listed = transactions::paged(&db, &user.id, &counted, 1, 50)
        .await
        .unwrap();
    let sum = |flow: FinanceEntryType| -> f64 {
        listed
            .transactions
            .iter()
            .filter(|t| t.flow == flow)
            .map(|t| t.amount)
            .sum()
    };
    assert_eq!(sum(FinanceEntryType::Income), summary.total_income);
    assert_eq!(sum(FinanceEntryType::Expense), summary.total_expenses);
    // ...and the opposite lists what they leave out.
    let left_out = TransactionFilters {
        counted: Some(false),
        ..filters.clone()
    };
    let listed = transactions::paged(&db, &user.id, &left_out, 1, 50)
        .await
        .unwrap();
    let mut names: Vec<_> = listed
        .transactions
        .iter()
        .map(|t| t.transaction_id.clone())
        .collect();
    names.sort();
    let mut expected: Vec<_> = ["paid", "received", "loan-received", "loan-interest"]
        .map(id)
        .to_vec();
    expected.sort();
    assert_eq!(names, expected);

    repo::disconnect(&db, &user.id, None).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&user.id)
        .execute(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_bank_that_needs_a_new_sign_in_is_flagged_until_it_syncs_again() {
    let Some(db) = test_db().await else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };

    let run = uuid::Uuid::new_v4().simple().to_string();
    let user = users::find_or_create_by_email(&db, &format!("relogin-{run}@example.com"))
        .await
        .unwrap();
    let other = users::find_or_create_by_email(&db, &format!("relogin-other-{run}@example.com"))
        .await
        .unwrap();
    let item_id = format!("item-{run}");
    let accounts = vec![account(&format!("acc-{run}"))];
    let snapshot = ItemSnapshot {
        item_id: &item_id,
        encrypted_access_token: encrypt_plaid_token("access-sandbox-xyz", "secret").unwrap(),
        institution_name: Some("Test Bank"),
        cursor: Some("cursor-1"),
        accounts: &accounts,
        transactions: &[],
        removed_transaction_ids: &[],
        prune_missing_transactions: true,
    };
    let login_required =
        |state: finance_backend::models::BankConnectionState| state.connections[0].login_required;

    repo::save_snapshot(&db, &user.id, &snapshot).await.unwrap();
    assert!(!login_required(
        repo::connection_state(&db, &user.id).await.unwrap()
    ));

    // Another user can't flag someone else's bank.
    repo::set_login_required(&db, &other.id, &item_id)
        .await
        .unwrap();
    assert!(!login_required(
        repo::connection_state(&db, &user.id).await.unwrap()
    ));

    repo::set_login_required(&db, &user.id, &item_id)
        .await
        .unwrap();
    assert!(login_required(
        repo::connection_state(&db, &user.id).await.unwrap()
    ));

    // Once the user has signed in again, the next successful sync clears it.
    repo::save_snapshot(&db, &user.id, &snapshot).await.unwrap();
    assert!(!login_required(
        repo::connection_state(&db, &user.id).await.unwrap()
    ));

    repo::disconnect(&db, &user.id, None).await.unwrap();
}

#[tokio::test]
async fn a_rule_sorts_later_transactions_from_the_same_merchant() {
    let Some(db) = test_db().await else {
        eprintln!("TEST_DATABASE_URL not set: skipping database test");
        return;
    };

    let run = uuid::Uuid::new_v4().simple().to_string();
    let id = |name: &str| format!("{name}-{run}");
    let user = users::find_or_create_by_email(&db, &format!("plaid-rule-{run}@example.com"))
        .await
        .unwrap();
    let (food, coffee): (String, String) = sqlx::query_as(
        "SELECT c.id, sc.id FROM categories c JOIN subcategories sc ON sc.category_id = c.id
         WHERE c.user_id IS NULL AND c.name = 'Food' AND sc.name = 'Coffee'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let shopping: String = sqlx::query_scalar(
        "SELECT id FROM categories WHERE user_id IS NULL AND type = 'expense' AND name = 'Shopping'",
    )
    .fetch_one(&db)
    .await
    .unwrap();

    let accounts = vec![account(&id("acc"))];
    let cafe = |tx_id: &str, merchant: &str| {
        let mut t = tx(
            &id(tx_id),
            &id("acc"),
            &format!("{merchant} MONTREAL QC"),
            4.5,
            FinanceEntryType::Expense,
            Some(("FOOD_AND_DRINK", "FOOD_AND_DRINK_RESTAURANT")),
        );
        t.merchant_name = Some(merchant.into());
        t
    };
    let sync = |transactions: Vec<BankTransaction>| {
        let db = db.clone();
        let user_id = user.id.clone();
        let item = id("item");
        let accounts = accounts.clone();
        async move {
            repo::save_snapshot(
                &db,
                &user_id,
                &ItemSnapshot {
                    item_id: &item,
                    encrypted_access_token: encrypt_plaid_token("access-sandbox-xyz", "secret")
                        .unwrap(),
                    institution_name: Some("Test Bank"),
                    cursor: None,
                    accounts: &accounts,
                    transactions: &transactions,
                    removed_transaction_ids: &[],
                    prune_missing_transactions: false,
                },
            )
            .await
            .unwrap();
            repo::connection_state(&db, &user_id).await.unwrap()
        }
    };

    // Without a rule, the bank's category decides: plain Food.
    let state = sync(vec![cafe("first", "Cafe Olimpico")]).await;
    let first = find(&state.recent_transactions, &id("first")).unwrap();
    assert_eq!(first.category_id.as_deref(), Some(food.as_str()));
    assert_eq!(first.sub_category_id, None);

    // The user files it under Food > Coffee for similar ones too, which saves a rule.
    let change = TransactionOverride {
        category_id: Some(food.clone()),
        sub_category_id: Some(coffee.clone()),
        flow: None,
        is_internal: None,
    };
    transactions::update_similar(&db, &user.id, &id("first"), &change)
        .await
        .unwrap();
    category_rules::save_from_transaction(&db, &user.id, &id("first"), &change)
        .await
        .unwrap();
    let rules = category_rules::list(&db, &user.id).await.unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].merchant, "Cafe Olimpico");
    assert_eq!(rules[0].sub_category_name.as_deref(), Some("Coffee"));

    // Then moves the first one by hand: syncing again must not undo that.
    transactions::update_override(
        &db,
        &user.id,
        &id("first"),
        &TransactionOverride {
            category_id: Some(shopping.clone()),
            sub_category_id: None,
            flow: None,
            is_internal: None,
        },
    )
    .await
    .unwrap();

    // A later visit, spelled a bit differently, follows the rule; an unrelated merchant doesn't.
    let mut other = cafe("other", "Shell");
    other.personal_finance_category = Some("TRANSPORTATION".into());
    let state = sync(vec![
        cafe("first", "Cafe Olimpico"),
        cafe("second", "CAFE OLIMPICO"),
        other,
    ])
    .await;
    let first = find(&state.recent_transactions, &id("first")).unwrap();
    assert_eq!(first.category_id.as_deref(), Some(shopping.as_str()));
    let second = find(&state.recent_transactions, &id("second")).unwrap();
    assert_eq!(second.category_id.as_deref(), Some(food.as_str()));
    assert_eq!(second.sub_category_id.as_deref(), Some(coffee.as_str()));
    let other = find(&state.recent_transactions, &id("other")).unwrap();
    assert_eq!(other.category_name.as_deref(), Some("Transport"));

    // Saving again for the same merchant replaces the rule; deleting it stops it.
    category_rules::save_from_transaction(&db, &user.id, &id("second"), &change)
        .await
        .unwrap();
    let rules = category_rules::list(&db, &user.id).await.unwrap();
    assert_eq!(rules.len(), 1);
    category_rules::delete(&db, &user.id, &rules[0].id)
        .await
        .unwrap();
    let state = sync(vec![cafe("third", "Cafe Olimpico")]).await;
    let third = find(&state.recent_transactions, &id("third")).unwrap();
    assert_eq!(third.sub_category_id, None);

    repo::disconnect(&db, &user.id, None).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&user.id)
        .execute(&db)
        .await
        .unwrap();
}
