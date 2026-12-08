//! End-to-end API tests: requests go through the real router (auth, rate limits, routes,
//! services, SQL) against a real database.
//!
//! Runs only when `TEST_DATABASE_URL` points at a scratch database, empty or not (never your real
//! one: each run adds users with random emails and leaves them there); the migrations are applied
//! first. Otherwise every test returns early.
//!
//! ```bash
//! TEST_DATABASE_URL=postgres://postgres:postgres@localhost:5433/finance_app_test cargo test --test api
//! ```
//!
//! Sign-in codes are neither emailed nor printed: after asking for one, a test replaces the stored
//! hash with the hash of `CODE`. Each test builds its own app, so rate limits don't carry over.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use finance_backend::config::Config;
use finance_backend::crypto::{encrypt_plaid_token, sha256_hex};
use finance_backend::repositories::plaid::{self as plaid_repo, ItemSnapshot};
use finance_backend::state::AppState;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sqlx::PgPool;
use tower::ServiceExt;

const CODE: &str = "123456";
const PLAID_SECRET: &str = "plaid-secret";

struct Api {
    app: Router,
    db: PgPool,
}

struct Res {
    status: StatusCode,
    cookies: HashMap<String, String>,
    headers: HeaderMap,
    body: Value,
}

impl Res {
    /// Checks the status and returns the JSON body.
    #[track_caller]
    fn expect(&self, status: u16) -> Value {
        assert_eq!(self.status.as_u16(), status, "body: {}", self.body);
        self.body.clone()
    }
}

fn new_email() -> String {
    format!("e2e-{}@example.com", uuid::Uuid::new_v4().simple())
}

/// `[{..}, ..]` → the item whose `key` equals `value`.
#[track_caller]
fn find<'a>(list: &'a Value, key: &str, value: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|item| item[key] == value)
        .unwrap_or_else(|| panic!("no item with {key} = {value} in {list}"))
}

impl Api {
    async fn new() -> Option<Api> {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let config = Config {
            port: 0,
            database_url: url.clone(),
            frontend_origin: "http://localhost:5173".into(),
            client_ip_header: None,
            app_name: "Test".into(),
            is_production: false,
            jwt_access_secret: "access-secret".into(),
            jwt_refresh_secret: "refresh-secret".into(),
            access_token_ttl: Duration::from_secs(600),
            refresh_token_ttl: Duration::from_secs(3600),
            auth_code_ttl: Duration::from_secs(600),
            smtp: None,
            // No Plaid credentials: nothing here may call Plaid.
            plaid: None,
            plaid_token_encryption_secret: PLAID_SECRET.into(),
        };
        let db = PgPool::connect(&url).await.unwrap();
        finance_backend::db::migrate(&db).await.unwrap();
        let app = finance_backend::app(AppState::new(config, db.clone()).unwrap()).unwrap();
        Some(Api { app, db })
    }

    async fn send(
        &self,
        method: &str,
        path: &str,
        headers: &[(header::HeaderName, String)],
        body: Option<Value>,
    ) -> Res {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let request = match body {
            Some(body) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();

        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let cookies = headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| {
                let (name, rest) = value.to_str().ok()?.split_once('=')?;
                Some((name.to_string(), rest.split(';').next()?.to_string()))
            })
            .collect();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Res {
            status,
            cookies,
            headers,
            body,
        }
    }

    /// A request signed in with `token` (an access token), or anonymous with `None`.
    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Res {
        let headers: Vec<_> = token
            .map(|t| (header::AUTHORIZATION, format!("Bearer {t}")))
            .into_iter()
            .collect();
        self.send(method, path, &headers, body).await
    }

    /// A request carrying cookies, as the browser sends them.
    async fn call_with_cookies(&self, method: &str, path: &str, cookies: &[(&str, &str)]) -> Res {
        let cookie = cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        self.send(method, path, &[(header::COOKIE, cookie)], None)
            .await
    }

    /// Makes `CODE` the newest pending sign-in code for `email`.
    async fn set_known_code(&self, email: &str) {
        let result = sqlx::query(
            "UPDATE login_codes SET code_hash = $1
             WHERE id = (SELECT id FROM login_codes WHERE email = $2 AND consumed_at IS NULL
                         ORDER BY created_at DESC LIMIT 1)",
        )
        .bind(sha256_hex(CODE))
        .bind(email)
        .execute(&self.db)
        .await
        .unwrap();
        assert_eq!(result.rows_affected(), 1, "no pending code for {email}");
    }

    /// Signs in (creating the user if needed) and returns an access token. Uses two of the five
    /// requests the code endpoints allow per app.
    async fn sign_in(&self, email: &str) -> String {
        self.call(
            "POST",
            "/v1/auth/request-code",
            None,
            Some(json!({ "email": email })),
        )
        .await
        .expect(200);
        self.set_known_code(email).await;
        let res = self
            .call(
                "POST",
                "/v1/auth/verify-code",
                None,
                Some(json!({ "email": email, "code": CODE })),
            )
            .await;
        res.expect(200);
        res.cookies["access_token"].clone()
    }

    async fn get(&self, path: &str, token: &str) -> Value {
        self.call("GET", path, Some(token), None).await.expect(200)
    }
}

// ── Auth ─────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn register_verify_refresh_and_logout() {
    let Some(api) = Api::new().await else { return };
    let email = new_email();
    let register = |email: String, birth_date: &str| json!({ "email": email, "name": "Ada", "birthDate": birth_date });

    api.call(
        "POST",
        "/v1/auth/register",
        None,
        Some(register(email.clone(), "1990-02-30")),
    )
    .await
    .expect(400);
    // The email is stored lowercase.
    api.call(
        "POST",
        "/v1/auth/register",
        None,
        Some(register(email.to_uppercase(), "1990-02-14")),
    )
    .await
    .expect(201);
    api.set_known_code(&email).await;

    let verify = |code: &str| json!({ "email": email, "code": code });
    api.call("POST", "/v1/auth/verify-code", None, Some(verify("000000")))
        .await
        .expect(401);
    let res = api
        .call("POST", "/v1/auth/verify-code", None, Some(verify(CODE)))
        .await;
    let body = res.expect(200);
    assert_eq!(body["user"]["email"], email);
    assert_eq!(body["user"]["birthDate"], "1990-02-14");
    assert!(body["user"].get("phone").is_none(), "{body}");
    let session = res.cookies.clone();
    assert!(!session["access_token"].is_empty() && !session["refresh_token"].is_empty());
    // A code works once.
    api.call("POST", "/v1/auth/verify-code", None, Some(verify(CODE)))
        .await
        .expect(401);

    let me = api
        .call_with_cookies(
            "GET",
            "/v1/auth/me",
            &[("access_token", &session["access_token"])],
        )
        .await
        .expect(200);
    assert_eq!(me["user"]["name"], "Ada");

    // Refreshing rotates the refresh token.
    let res = api
        .call_with_cookies(
            "POST",
            "/v1/auth/refresh",
            &[("refresh_token", &session["refresh_token"])],
        )
        .await;
    res.expect(200);
    let rotated = res.cookies.clone();
    assert_ne!(rotated["refresh_token"], session["refresh_token"]);
    // Right after, the old token still works once more for a concurrent request (a reloaded tab,
    // a preload), so that request doesn't sign the user out.
    let old_refresh = json!({ "refreshToken": session["refresh_token"] });
    let res = api
        .call("POST", "/v1/auth/refresh", None, Some(old_refresh.clone()))
        .await;
    res.expect(200);
    let lost = res.cookies.clone();

    // Later on, it still works while its successor was never used: the response carrying the
    // successor probably never reached the browser (a reload, a dropped connection).
    let backdate = |column: &'static str, token: String| {
        let db = api.db.clone();
        async move {
            sqlx::query(&format!(
                "UPDATE refresh_tokens SET {column} = {column} - INTERVAL '1 minute' WHERE token_hash = $1"
            ))
            .bind(sha256_hex(&token))
            .execute(&db)
            .await
            .unwrap();
        }
    };
    backdate("rotated_at", session["refresh_token"].clone()).await;
    backdate("created_at", lost["refresh_token"].clone()).await;
    let res = api
        .call("POST", "/v1/auth/refresh", None, Some(old_refresh.clone()))
        .await;
    res.expect(200);
    let recovered = res.cookies.clone();
    // The successor that got lost is revoked: only the new one counts.
    api.call_with_cookies(
        "POST",
        "/v1/auth/refresh",
        &[("refresh_token", &lost["refresh_token"])],
    )
    .await
    .expect(401);

    // Once its successor has been used, the old token is dead.
    api.call_with_cookies(
        "POST",
        "/v1/auth/refresh",
        &[("refresh_token", &recovered["refresh_token"])],
    )
    .await
    .expect(200);
    api.call("POST", "/v1/auth/refresh", None, Some(old_refresh))
        .await
        .expect(401);

    // Refreshes that race with the same token all get a session.
    let previous = rotated;
    let cookie = [("refresh_token", previous["refresh_token"].as_str())];
    let (a, b) = tokio::join!(
        api.call_with_cookies("POST", "/v1/auth/refresh", &cookie),
        api.call_with_cookies("POST", "/v1/auth/refresh", &cookie),
    );
    a.expect(200);
    b.expect(200);
    let rotated = a.cookies.clone();

    // Logging out clears both cookies and revokes the refresh token.
    let res = api
        .call_with_cookies(
            "POST",
            "/v1/auth/logout",
            &[
                ("access_token", &rotated["access_token"]),
                ("refresh_token", &rotated["refresh_token"]),
            ],
        )
        .await;
    res.expect(200);
    assert_eq!(res.cookies["access_token"], "");
    assert_eq!(res.cookies["refresh_token"], "");
    api.call_with_cookies(
        "POST",
        "/v1/auth/refresh",
        &[("refresh_token", &rotated["refresh_token"])],
    )
    .await
    .expect(401);
    // The logout also ends the grace period of the token rotated just before.
    api.call_with_cookies("POST", "/v1/auth/refresh", &cookie)
        .await
        .expect(401);
}

#[tokio::test]
async fn registering_again_does_not_change_an_existing_profile() {
    let Some(api) = Api::new().await else { return };
    let email = new_email();
    let profile = |name: &str, birth_date: &str| json!({ "email": email, "name": name, "birthDate": birth_date });

    api.call(
        "POST",
        "/v1/auth/register",
        None,
        Some(profile("Ada", "1990-02-14")),
    )
    .await
    .expect(201);
    // Anyone can submit the form with this email; it must not change the account's details.
    api.call(
        "POST",
        "/v1/auth/register",
        None,
        Some(profile("Mallory", "2000-01-01")),
    )
    .await
    .expect(201);
    let token = api.sign_in(&email).await;
    let me = api.get("/v1/auth/me", &token).await;
    assert_eq!(me["user"]["name"], "Ada");
    assert_eq!(me["user"]["birthDate"], "1990-02-14");
}

#[tokio::test]
async fn registering_fills_in_a_profile_that_is_still_empty() {
    let Some(api) = Api::new().await else { return };
    let email = new_email();
    // Signing in with a new email creates an account without a profile.
    let token = api.sign_in(&email).await;
    assert!(api.get("/v1/auth/me", &token).await["user"]["name"].is_null());

    api.call(
        "POST",
        "/v1/auth/register",
        None,
        Some(json!({ "email": email, "name": "Grace", "birthDate": "1985-12-09" })),
    )
    .await
    .expect(201);
    let me = api.get("/v1/auth/me", &token).await;
    assert_eq!(me["user"]["name"], "Grace");
    assert_eq!(me["user"]["birthDate"], "1985-12-09");
}

#[tokio::test]
async fn onboarding_is_offered_until_finished() {
    let Some(api) = Api::new().await else { return };
    let token = api.sign_in(&new_email()).await;
    let finished = |me: Value| me["user"]["onboardingFinished"].clone();
    assert_eq!(finished(api.get("/v1/auth/me", &token).await), json!(false));

    for value in [true, false, true] {
        api.call(
            "PUT",
            "/v1/user/onboarding",
            Some(&token),
            Some(json!({ "finished": value })),
        )
        .await
        .expect(204);
        assert_eq!(finished(api.get("/v1/auth/me", &token).await), json!(value));
    }
}

#[tokio::test]
async fn manual_assets_and_debts_count_in_net_worth() {
    let Some(api) = Api::new().await else { return };
    let token = api.sign_in(&new_email()).await;
    let other = api.sign_in(&new_email()).await;

    let empty = api.get("/v1/net-worth", &token).await;
    assert_eq!(empty["total"], json!(0.0));
    assert_eq!(empty["history"], json!([]));

    let car = api
        .call(
            "POST",
            "/v1/assets",
            Some(&token),
            Some(json!({ "name": "Car", "value": 12000, "valueDate": "2026-01-15" })),
        )
        .await;
    car.expect(201);
    let car_id = car.body["id"].as_str().unwrap().to_string();
    api.call(
        "POST",
        "/v1/assets",
        Some(&token),
        Some(json!({ "name": "Student loan", "isDebt": true, "value": "4500.50" })),
    )
    .await
    .expect(201);
    api.call(
        "POST",
        "/v1/assets",
        Some(&token),
        Some(json!({ "name": "", "value": 1 })),
    )
    .await
    .expect(400);
    api.call(
        "POST",
        "/v1/assets",
        Some(&token),
        Some(json!({ "name": "Boat", "value": -5 })),
    )
    .await
    .expect(400);

    let worth = api.get("/v1/net-worth?range=all", &token).await;
    assert_eq!(worth["assets"], json!(12000.0));
    assert_eq!(worth["debts"], json!(4500.5));
    assert_eq!(worth["total"], json!(7499.5));
    let history = worth["history"].as_array().unwrap();
    assert_eq!(
        history[0]["date"], "2026-01-15",
        "starts at the first value"
    );
    assert_eq!(
        history[0]["total"],
        json!(12000.0),
        "the loan counts from today"
    );
    assert_eq!(history.last().unwrap()["total"], json!(7499.5));
    api.call("GET", "/v1/net-worth?range=week", Some(&token), None)
        .await
        .expect(400);

    // Someone else can't see, change or delete it.
    assert_eq!(api.get("/v1/assets", &other).await, json!([]));
    let path = format!("/v1/assets/{car_id}");
    api.call(
        "PUT",
        &path,
        Some(&other),
        Some(json!({ "name": "Mine", "value": 1 })),
    )
    .await
    .expect(404);
    api.call("DELETE", &path, Some(&other), None)
        .await
        .expect(404);

    let updated = api
        .call(
            "PUT",
            &path,
            Some(&token),
            Some(json!({ "name": "Car", "value": 11000, "valueDate": "2026-06-01" })),
        )
        .await;
    updated.expect(200);
    assert_eq!(updated.body["value"], json!(11000.0));
    api.call("DELETE", &path, Some(&token), None)
        .await
        .expect(204);
    assert_eq!(
        api.get("/v1/net-worth", &token).await["total"],
        json!(-4500.5)
    );
}

#[tokio::test]
async fn code_endpoints_share_a_rate_limit() {
    let Some(api) = Api::new().await else { return };
    for _ in 0..5 {
        let res = api
            .call(
                "POST",
                "/v1/auth/request-code",
                None,
                Some(json!({ "email": "not-an-email" })),
            )
            .await;
        assert_ne!(res.status, StatusCode::TOO_MANY_REQUESTS);
    }
    let body = json!({ "email": new_email(), "name": "Ada", "birthDate": "1990-02-14" });
    api.call(
        "POST",
        "/v1/auth/request-code",
        None,
        Some(json!({ "email": new_email() })),
    )
    .await
    .expect(429);
    // Registering sends a code too, so it counts against the same limit.
    api.call("POST", "/v1/auth/register", None, Some(body))
        .await
        .expect(429);
    api.call(
        "POST",
        "/v1/auth/verify-code",
        None,
        Some(json!({ "email": new_email(), "code": CODE })),
    )
    .await
    .expect(429);
}

/// Every page the SvelteKit server renders calls the API from the same IP. Signed-in requests are
/// counted per user, so one person's browsing (or a crowd of users) can't run that IP out and get
/// everyone's session check refused, which used to sign people out.
#[tokio::test]
async fn signed_in_requests_are_limited_per_user_not_per_ip() {
    let Some(api) = Api::new().await else { return };
    let ada = api.sign_in(&new_email()).await;
    let bob = api.sign_in(&new_email()).await;

    // The anonymous budget of this IP (120 a minute, 4 used to sign in) runs out...
    for _ in 4..120 {
        let res = api.call("GET", "/v1/auth/me", None, None).await;
        assert_ne!(res.status, StatusCode::TOO_MANY_REQUESTS);
    }
    api.call("GET", "/v1/auth/me", None, None).await.expect(429);
    // ...without touching signed-in users.
    api.get("/v1/auth/me", &ada).await;

    // Each user has a budget of their own (300 a minute).
    for _ in 1..300 {
        let res = api.call("GET", "/v1/auth/me", Some(&ada), None).await;
        assert_ne!(res.status, StatusCode::TOO_MANY_REQUESTS);
    }
    api.call("GET", "/v1/auth/me", Some(&ada), None)
        .await
        .expect(429);
    api.get("/v1/auth/me", &bob).await;
}

// ── Categories ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn categories_a_user_creates_are_private() {
    let Some(api) = Api::new().await else { return };
    let a = api.sign_in(&new_email()).await;
    let b = api.sign_in(&new_email()).await;

    let defaults = api.get("/v1/transactions/categories", &b).await;
    assert!(defaults.as_array().unwrap().len() >= 10);
    let food = find(&defaults, "name", "Food");
    let housing = find(&defaults, "name", "Housing");

    let new_category = |name: &str| json!({ "type": "expense", "name": name });
    let pets = api
        .call(
            "POST",
            "/v1/transactions/categories",
            Some(&a),
            Some(new_category("Pets")),
        )
        .await
        .expect(201);
    let again = api
        .call(
            "POST",
            "/v1/transactions/categories",
            Some(&a),
            Some(new_category("pets")),
        )
        .await
        .expect(201);
    assert_eq!(again["id"], pets["id"], "names match regardless of case");
    // Asking for a default category's name gives the default, not a private copy.
    let food_again = api
        .call(
            "POST",
            "/v1/transactions/categories",
            Some(&a),
            Some(new_category("food")),
        )
        .await
        .expect(201);
    assert_eq!(food_again["id"], food["id"]);
    api.call(
        "POST",
        "/v1/transactions/categories",
        Some(&a),
        Some(json!({ "name": "X" })),
    )
    .await
    .expect(400);

    // A sees it; B doesn't, and gets a separate category with the same name.
    find(
        &api.get("/v1/transactions/categories", &a).await,
        "id",
        pets["id"].as_str().unwrap(),
    );
    let seen_by_b = api.get("/v1/transactions/categories", &b).await;
    assert_eq!(
        seen_by_b, defaults,
        "B's list must not change when A adds a category"
    );
    let b_pets = api
        .call(
            "POST",
            "/v1/transactions/categories",
            Some(&b),
            Some(new_category("Pets")),
        )
        .await
        .expect(201);
    assert_ne!(b_pets["id"], pets["id"]);

    // B can't use A's category by id anywhere.
    let manual = |category_id: &Value| json!({ "name": "Vet", "date": "2026-11-02", "amount": 80, "flow": "expense", "categoryId": category_id });
    api.call(
        "POST",
        "/v1/transactions",
        Some(&b),
        Some(manual(&pets["id"])),
    )
    .await
    .expect(400);
    let tx = api
        .call(
            "POST",
            "/v1/transactions",
            Some(&b),
            Some(manual(&Value::Null)),
        )
        .await
        .expect(201);
    let tx_path = format!("/v1/transactions/{}", tx["transactionId"].as_str().unwrap());
    api.call(
        "PATCH",
        &tx_path,
        Some(&b),
        Some(json!({ "categoryId": pets["id"] })),
    )
    .await
    .expect(400);
    let plan_item =
        json!({ "categoryId": pets["id"], "amount": 10, "period": "monthly", "flow": "expense" });
    api.call(
        "POST",
        "/v1/budgets",
        Some(&b),
        Some(json!({ "name": "Plan", "items": [plan_item] })),
    )
    .await
    .expect(400);
    let entry = json!({ "type": "expense", "name": "Vet", "categoryId": pets["id"], "amount": 80, "rawAmount": "80", "frequency": "monthly" });
    api.call("POST", "/v1/transactions/entries", Some(&b), Some(entry))
        .await
        .expect(400);
    // By name, B's entry goes to B's own category.
    let entry = json!({ "type": "expense", "name": "Vet", "categoryName": "Pets", "amount": 80, "rawAmount": "80", "frequency": "monthly" });
    let saved = api
        .call("POST", "/v1/transactions/entries", Some(&b), Some(entry))
        .await
        .expect(201);
    assert_eq!(saved["categoryId"], b_pets["id"]);

    // A sub-category must belong to the category it's given with.
    let housing_sub = &housing["subCategories"][0]["id"];
    let mismatched = json!({ "name": "Rent", "date": "2026-11-01", "amount": 900, "flow": "expense",
                             "categoryId": food["id"], "subCategoryId": housing_sub });
    api.call("POST", "/v1/transactions", Some(&a), Some(mismatched))
        .await
        .expect(400);
    let mismatched = json!({ "categoryId": food["id"], "subCategoryId": housing_sub, "amount": 1, "period": "monthly" });
    api.call(
        "POST",
        "/v1/budgets",
        Some(&a),
        Some(json!({ "name": "Plan", "items": [mismatched] })),
    )
    .await
    .expect(400);
}

// ── Entries, settings, budget plans ──────────────────────────────────────────

#[tokio::test]
async fn recurring_entries_settings_and_budget_plans() {
    let Some(api) = Api::new().await else { return };
    let token = api.sign_in(&new_email()).await;
    let t = Some(token.as_str());
    let categories = api.get("/v1/transactions/categories", &token).await;
    let food = find(&categories, "name", "Food");
    let housing = find(&categories, "name", "Housing");

    // Recurring entries
    let salary = api
        .call(
            "POST",
            "/v1/transactions/entries",
            t,
            Some(json!({
            "type": "income", "name": "Salary", "categoryName": "Freelance Gig",
            "amount": "5000.5", "rawAmount": "5000.50", "frequency": "monthly" })),
        )
        .await
        .expect(201);
    assert_eq!(salary["amount"], 5000.5);
    assert_eq!(salary["categoryName"], "Freelance Gig");
    let entries = api
        .get("/v1/transactions/entries?type=income", &token)
        .await;
    assert_eq!(entries.as_array().unwrap().len(), 1);
    assert_eq!(entries[0]["type"], "income");
    api.call("GET", "/v1/transactions/entries?type=weird", t, None)
        .await
        .expect(400);
    api.call(
        "POST",
        "/v1/transactions/entries",
        t,
        Some(json!({
        "type": "income", "name": "X", "amount": 1, "rawAmount": "1", "frequency": "monthly" })),
    )
    .await
    .expect(400);

    let costs = api
        .call("PUT", "/v1/transactions/costs", t, Some(json!([
            { "id": uuid::Uuid::new_v4().to_string(), "name": "Rent", "categoryId": housing["id"],
              "amount": 1500, "rawAmount": "1500", "frequency": "monthly" },
            { "id": uuid::Uuid::new_v4().to_string(), "name": "Gym", "categoryName": "Gym Stuff",
              "amount": 40, "rawAmount": "40", "frequency": "monthly" },
        ])))
        .await
        .expect(200);
    assert_eq!(costs.as_array().unwrap().len(), 2);
    let costs = api
        .call("PUT", "/v1/transactions/costs", t, Some(json!([costs[0]])))
        .await
        .expect(200);
    assert_eq!(costs.as_array().unwrap().len(), 1);
    api.call(
        "PUT",
        "/v1/transactions/costs",
        t,
        Some(json!([{ "name": "no id" }])),
    )
    .await
    .expect(400);

    // Settings, including the projection page's fields
    let defaults = api.get("/v1/settings", &token).await;
    assert_eq!(defaults["annualReturn"], 7.0);
    assert_eq!(defaults["years"], 20.0);
    assert_eq!(defaults["fiTarget"], 0.0);
    assert_eq!(defaults["pessimisticReturn"], 4.0);
    assert_eq!(defaults["optimisticReturn"], 10.0);
    assert_eq!(defaults["inflationRate"], 3.0);
    assert_eq!(defaults["showPessimistic"], true);
    assert_eq!(defaults["showRealValues"], false);

    let base = json!({ "annualReturn": 6.5, "years": 25, "initialAmount": 10000, "dividendYield": 1.5,
                       "incomeGrowth": 3, "expenseGrowth": "2.5" });
    let saved = api
        .call("PUT", "/v1/settings", t, Some(base.clone()))
        .await
        .expect(200);
    assert_eq!(saved, api.get("/v1/settings", &token).await);
    assert_eq!(saved["expenseGrowth"], 2.5);
    assert_eq!(
        saved["fiTarget"], 0.0,
        "fields left out keep their saved value"
    );

    let mut full = base.clone();
    full.as_object_mut().unwrap().extend(
        json!({ "fiTarget": 1_000_000, "pessimisticReturn": 3, "optimisticReturn": 11, "showPessimistic": false,
                "showOptimistic": true, "inflationRate": "2.5", "showRealValues": true })
            .as_object()
            .unwrap()
            .clone(),
    );
    api.call("PUT", "/v1/settings", t, Some(full))
        .await
        .expect(200);
    // The Settings page sends only the first six fields: the projection page's values stay.
    api.call("PUT", "/v1/settings", t, Some(base.clone()))
        .await
        .expect(200);
    let got = api.get("/v1/settings", &token).await;
    assert_eq!(got["fiTarget"], 1_000_000.0);
    assert_eq!(got["pessimisticReturn"], 3.0);
    assert_eq!(got["showPessimistic"], false);
    assert_eq!(got["inflationRate"], 2.5);
    assert_eq!(got["showRealValues"], true);
    api.call("PUT", "/v1/settings", t, Some(json!({ "years": 5 })))
        .await
        .expect(400);
    let mut negative = base.clone();
    negative["fiTarget"] = json!(-1);
    api.call("PUT", "/v1/settings", t, Some(negative))
        .await
        .expect(400);

    let profile = api.get("/v1/user/finance", &token).await;
    assert_eq!(profile["revenues"].as_array().unwrap().len(), 1);
    assert_eq!(profile["costs"].as_array().unwrap().len(), 1);
    assert_eq!(profile["investmentSettings"]["years"], 25.0);
    assert_eq!(profile["investmentSettings"]["fiTarget"], 1_000_000.0);
    assert!(profile["categories"].as_array().unwrap().len() >= 10);

    // Budget plans
    let sub = &food["subCategories"][0];
    let plan = api
        .call(
            "POST",
            "/v1/budgets",
            t,
            Some(json!({ "name": "Monthly", "items": [
            { "categoryId": food["id"], "amount": 400, "period": "monthly", "flow": "expense" },
            { "subCategoryId": sub["id"], "amount": "50", "period": "weekly" },
            { "amount": 3000, "period": "monthly", "flow": "income" },
        ] })),
        )
        .await
        .expect(201);
    assert_eq!(plan["items"][0]["categoryName"], "Food");
    assert_eq!(plan["items"][1]["subCategoryName"], sub["name"]);
    assert_eq!(plan["items"][1]["categoryName"], "Food");
    for bad in [
        json!({ "name": "Bad", "items": [{ "amount": -1, "period": "monthly" }] }),
        json!({ "name": "Bad", "items": [{ "categoryId": food["id"], "amount": 1, "period": "monthly", "flow": "income" }] }),
        json!({ "name": "Bad", "items": [] }),
    ] {
        api.call("POST", "/v1/budgets", t, Some(bad))
            .await
            .expect(400);
    }
    let lean = api
        .call(
            "POST",
            "/v1/budgets",
            t,
            Some(json!({ "name": "Lean", "items": [{ "amount": 10, "period": "yearly" }] })),
        )
        .await
        .expect(201);

    // Buffer funds and savings goals live on their own, outside plans.
    let buffer = api
        .call(
            "POST",
            "/v1/goals",
            t,
            Some(
                json!({ "kind": "buffer", "name": " Small repairs ", "targetAmount": 500,
                         "savedAmount": 480, "monthlyAmount": "50" }),
            ),
        )
        .await
        .expect(201);
    assert_eq!(buffer["name"], "Small repairs");
    assert_eq!(buffer["status"], "active");
    assert_eq!(buffer["monthlyNeed"], 20.0, "only what is missing");
    assert_eq!(buffer["budgetAmount"], 20.0);
    assert_eq!(buffer["thisMonth"], Value::Null);
    let goal = api
        .call(
            "POST",
            "/v1/goals",
            t,
            Some(
                json!({ "kind": "goal", "name": "MacBook Pro", "targetAmount": "2400",
                         "savedAmount": 2400, "targetDate": "2020-01", "countsInBudget": false }),
            ),
        )
        .await
        .expect(201);
    assert_eq!(goal["targetDate"], "2020-01-01");
    assert_eq!(goal["status"], "done");
    assert_eq!(goal["budgetAmount"], 0.0);

    // The check-in adds what was put aside; answering again replaces the answer.
    let buffer_path = format!("/v1/goals/{}", buffer["id"].as_str().unwrap());
    let checked = api
        .call(
            "PUT",
            &format!("{buffer_path}/check-in"),
            t,
            Some(json!({ "amount": 20 })),
        )
        .await
        .expect(200);
    assert_eq!(checked["savedAmount"], 500.0);
    assert_eq!(checked["status"], "full");
    assert_eq!(checked["thisMonth"], 20.0);
    assert_eq!(
        checked["monthlyNeed"], 20.0,
        "this month's need doesn't move"
    );
    assert_eq!(checked["checkIns"].as_array().unwrap().len(), 1);
    let skipped = api
        .call(
            "PUT",
            &format!("{buffer_path}/check-in"),
            t,
            Some(json!({ "amount": 0 })),
        )
        .await
        .expect(200);
    assert_eq!(skipped["savedAmount"], 480.0);
    assert_eq!(skipped["budgetAmount"], 0.0);
    api.call(
        "PUT",
        &format!("{buffer_path}/check-in"),
        t,
        Some(json!({ "amount": -5 })),
    )
    .await
    .expect(400);

    let listed = api.get("/v1/goals", &token).await;
    assert_eq!(listed.as_array().unwrap().len(), 2);
    for bad in [
        json!({ "kind": "buffer", "name": "B", "targetAmount": 500 }),
        json!({ "kind": "buffer", "targetAmount": 500, "monthlyAmount": 50 }),
        json!({ "kind": "buffer", "name": "B", "monthlyAmount": 50 }),
        json!({ "kind": "buffer", "name": "B", "targetAmount": 500, "monthlyAmount": 50, "savedAmount": -1 }),
        json!({ "kind": "goal", "name": "G", "targetAmount": 500 }),
        json!({ "kind": "goal", "name": "G", "targetAmount": 500, "targetDate": "soon" }),
        json!({ "name": "G", "targetAmount": 500, "monthlyAmount": 5 }),
    ] {
        api.call("POST", "/v1/goals", t, Some(bad))
            .await
            .expect(400);
    }
    let updated = api
        .call(
            "PUT",
            &buffer_path,
            t,
            Some(
                json!({ "kind": "buffer", "name": "Repairs", "targetAmount": 500,
                         "savedAmount": 100, "monthlyAmount": 50, "countsInBudget": false }),
            ),
        )
        .await
        .expect(200);
    assert_eq!(updated["name"], "Repairs");
    assert_eq!(updated["budgetAmount"], 0.0);
    api.call("DELETE", &buffer_path, t, None).await.expect(204);
    api.call("DELETE", &buffer_path, t, None).await.expect(404);

    let plan_path = format!("/v1/budgets/{}", plan["id"].as_str().unwrap());
    let updated = api
        .call(
            "PUT",
            &plan_path,
            t,
            Some(json!({ "name": "Monthly v2", "items": [
            { "categoryId": food["id"], "amount": 450, "period": "biweekly" }] })),
        )
        .await
        .expect(200);
    assert_eq!(updated["name"], "Monthly v2");
    assert_eq!(updated["items"].as_array().unwrap().len(), 1);
    assert_eq!(updated["items"][0]["period"], "biweekly");
    api.call(
        "PUT",
        "/v1/budgets/nope",
        t,
        Some(json!({ "name": "X", "items": [{ "amount": 1, "period": "monthly" }] })),
    )
    .await
    .expect(404);

    api.call("PUT", &format!("{plan_path}/favorite"), t, Some(json!({})))
        .await
        .expect(204);
    api.call("PUT", "/v1/budgets/nope/favorite", t, Some(json!({})))
        .await
        .expect(404);
    let plans = api.get("/v1/budgets", &token).await;
    let favorites: Vec<_> = plans
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["isFavorite"] == true)
        .collect();
    assert_eq!(favorites.len(), 1);
    assert_eq!(
        favorites[0]["id"], plan["id"],
        "an unknown id must not clear the favorite"
    );
    let lean_path = format!("/v1/budgets/{}", lean["id"].as_str().unwrap());
    api.call("DELETE", &lean_path, t, None).await.expect(204);
    api.call("DELETE", &lean_path, t, None).await.expect(404);
}

// ── Transactions ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn transactions_list_summary_and_edits() {
    let Some(api) = Api::new().await else { return };
    let token = api.sign_in(&new_email()).await;
    let t = Some(token.as_str());
    let categories = api.get("/v1/transactions/categories", &token).await;
    let food = find(&categories, "name", "Food");
    let pets = api
        .call(
            "POST",
            "/v1/transactions/categories",
            t,
            Some(json!({ "type": "expense", "name": "Pets" })),
        )
        .await
        .expect(201);

    let mut txs = Vec::new();
    for (name, date, amount, flow) in [
        ("Blue Bottle Coffee", "2026-11-03", 4.5, "expense"),
        ("Blue Bottle Coffee #2", "2026-11-10", 6.0, "expense"),
        ("Paycheck", "2026-11-15", 3000.0, "income"),
        ("Groceries", "2026-10-20", 80.25, "expense"),
        ("CREDIT CARD PAYMENT", "2026-11-20", 500.0, "expense"),
    ] {
        let category = if name.contains("Coffee") {
            food["id"].clone()
        } else {
            Value::Null
        };
        txs.push(
            api.call("POST", "/v1/transactions", t, Some(json!({
                "name": name, "date": date, "amount": amount, "flow": flow, "categoryId": category })))
                .await
                .expect(201),
        );
    }
    assert_eq!(txs[0]["date"], "2026-11-03");
    assert_eq!(txs[0]["categoryName"], "Food");
    assert_eq!(txs[0]["category"], json!([]));
    api.call(
        "POST",
        "/v1/transactions",
        t,
        Some(json!({ "name": "x", "date": "2026-13-01", "amount": 1, "flow": "expense" })),
    )
    .await
    .expect(400);
    api.call(
        "POST",
        "/v1/transactions",
        t,
        Some(json!({ "name": "x", "date": "2026-01-01", "amount": 1, "flow": "sideways" })),
    )
    .await
    .expect(400);

    let page = api
        .get("/v1/transactions?month=2026-11&pageSize=2", &token)
        .await;
    assert_eq!(page["total"], 4);
    assert_eq!(page["totalPages"], 2);
    assert_eq!(page["transactions"].as_array().unwrap().len(), 2);
    let page = api
        .get(
            "/v1/transactions?search=bottle&sortBy=amount&sortDir=asc",
            &token,
        )
        .await;
    let amounts: Vec<_> = page["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["amount"].clone())
        .collect();
    assert_eq!(amounts, [json!(4.5), json!(6.0)]);
    let page = api
        .get("/v1/transactions?minAmount=100&flow=income", &token)
        .await;
    let names: Vec<_> = page["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].clone())
        .collect();
    assert_eq!(names, [json!("Paycheck")]);
    let res = api
        .call("GET", "/v1/transactions?month=2026-10", t, None)
        .await;
    res.expect(200);
    assert_eq!(res.headers[header::CACHE_CONTROL], "private, max-age=3600");

    let summary = api
        .get("/v1/transactions/summary?month=2026-11", &token)
        .await;
    assert_eq!(summary["totalIncome"], 3000.0);
    assert_eq!(summary["totalExpenses"], 10.5);
    assert_eq!(
        summary["transferCount"], 1,
        "the card payment counts as a transfer"
    );
    assert_eq!(summary["expenseTransactionCount"], 2);
    assert_eq!(
        summary["uncategorizedCount"], 1,
        "the paycheck; the card payment is a transfer"
    );
    let page = api
        .get("/v1/transactions?month=2026-11&uncategorized=true", &token)
        .await;
    assert_eq!(page["transactions"][0]["name"], "Paycheck");
    assert_eq!(page["total"], 1);
    assert_eq!(
        summary["categoryBreakdown"],
        json!([{ "category": "Food", "totalAmount": 10.5 }])
    );
    assert_eq!(
        summary["dailyExpenseBreakdown"].as_array().unwrap().len(),
        2
    );
    let both = api
        .get(
            "/v1/transactions/summary?month=2026-11&previousMonth=2026-10",
            &token,
        )
        .await;
    assert_eq!(both["previous"]["totalExpenses"], 80.25);
    assert_eq!(both["current"]["totalIncome"], 3000.0);

    let path = |tx: &Value| format!("/v1/transactions/{}", tx["transactionId"].as_str().unwrap());
    let patched = api
        .call(
            "PATCH",
            &path(&txs[3]),
            t,
            Some(json!({ "categoryId": pets["id"], "isInternal": true })),
        )
        .await
        .expect(200);
    assert_eq!(patched["categoryName"], "Pets");
    assert_eq!(patched["isInternal"], true);
    assert_eq!(patched["flow"], "expense");
    api.call(
        "PATCH",
        &path(&txs[0]),
        t,
        Some(json!({ "categoryId": pets["id"], "subCategoryId": null, "applyToSimilar": true })),
    )
    .await
    .expect(200);
    let page = api.get("/v1/transactions?search=bottle", &token).await;
    for tx in page["transactions"].as_array().unwrap() {
        assert_eq!(
            tx["categoryName"], "Pets",
            "similar transactions follow: {tx}"
        );
    }
    api.call(
        "PATCH",
        "/v1/transactions/nope",
        t,
        Some(json!({ "categoryId": null })),
    )
    .await
    .expect(404);
    api.call("DELETE", &path(&txs[4]), t, None)
        .await
        .expect(204);
    api.call("DELETE", &path(&txs[4]), t, None)
        .await
        .expect(404);
}

#[tokio::test]
async fn users_cannot_reach_each_others_data() {
    let Some(api) = Api::new().await else { return };
    let a = api.sign_in(&new_email()).await;
    let b = api.sign_in(&new_email()).await;

    let tx = api
        .call(
            "POST",
            "/v1/transactions",
            Some(&a),
            Some(json!({ "name": "Rent", "date": "2026-11-01", "amount": 900, "flow": "expense" })),
        )
        .await
        .expect(201);
    let plan = api
        .call(
            "POST",
            "/v1/budgets",
            Some(&a),
            Some(json!({ "name": "A", "items": [{ "amount": 1, "period": "monthly" }] })),
        )
        .await
        .expect(201);
    api.call(
        "PUT",
        "/v1/settings",
        Some(&a),
        Some(json!({ "annualReturn": 5, "years": 10, "initialAmount": 1,
        "dividendYield": 1, "incomeGrowth": 1, "expenseGrowth": 1, "fiTarget": 500000 })),
    )
    .await
    .expect(200);

    assert_eq!(api.get("/v1/budgets", &b).await, json!([]));
    assert_eq!(api.get("/v1/transactions", &b).await["total"], 0);
    assert_eq!(api.get("/v1/settings", &b).await["fiTarget"], 0.0);
    let tx_path = format!("/v1/transactions/{}", tx["transactionId"].as_str().unwrap());
    api.call(
        "PATCH",
        &tx_path,
        Some(&b),
        Some(json!({ "categoryId": null })),
    )
    .await
    .expect(404);
    api.call("DELETE", &tx_path, Some(&b), None)
        .await
        .expect(404);
    let plan_path = format!("/v1/budgets/{}", plan["id"].as_str().unwrap());
    api.call("DELETE", &plan_path, Some(&b), None)
        .await
        .expect(404);
    api.call(
        "PUT",
        &format!("{plan_path}/favorite"),
        Some(&b),
        Some(json!({})),
    )
    .await
    .expect(404);
    let goal = api
        .call(
            "POST",
            "/v1/goals",
            Some(&a),
            Some(json!({ "kind": "goal", "name": "Bike", "targetAmount": 900, "targetDate": "2030-01" })),
        )
        .await
        .expect(201);
    assert_eq!(api.get("/v1/goals", &b).await, json!([]));
    let goal_path = format!("/v1/goals/{}", goal["id"].as_str().unwrap());
    api.call(
        "PUT",
        &format!("{goal_path}/check-in"),
        Some(&b),
        Some(json!({ "amount": 10 })),
    )
    .await
    .expect(404);
    api.call(
        "PUT",
        &goal_path,
        Some(&b),
        Some(json!({ "kind": "goal", "name": "Mine", "targetAmount": 1, "targetDate": "2030-01" })),
    )
    .await
    .expect(404);
    api.call("DELETE", &goal_path, Some(&b), None)
        .await
        .expect(404);
    // Still there for A.
    assert_eq!(
        api.get("/v1/budgets", &a).await.as_array().unwrap().len(),
        1
    );
    assert_eq!(api.get("/v1/goals", &a).await[0]["name"], "Bike");

    // "Also change similar transactions" saves a rule, which only its owner sees and deletes.
    api.call(
        "PATCH",
        &tx_path,
        Some(&a),
        Some(json!({ "categoryId": null, "applyToSimilar": true })),
    )
    .await
    .expect(200);
    let rules = api.get("/v1/transactions/rules", &a).await;
    assert_eq!(rules[0]["merchant"], "Rent");
    assert_eq!(api.get("/v1/transactions/rules", &b).await, json!([]));
    let rule_path = format!(
        "/v1/transactions/rules/{}",
        rules[0]["id"].as_str().unwrap()
    );
    api.call("DELETE", &rule_path, Some(&b), None)
        .await
        .expect(404);
    api.call("DELETE", &rule_path, Some(&a), None)
        .await
        .expect(204);
    assert_eq!(api.get("/v1/transactions/rules", &a).await, json!([]));
}

// ── Bank connections (no Plaid credentials) ──────────────────────────────────

#[tokio::test]
async fn a_bank_is_only_deleted_after_plaid_revokes_it() {
    let Some(api) = Api::new().await else { return };
    let token = api.sign_in(&new_email()).await;
    let t = Some(token.as_str());

    let state = api.get("/v1/plaid/state", &token).await;
    assert_eq!(state["connected"], false);
    assert_eq!(state["connections"], json!([]));
    api.call("POST", "/v1/plaid/sync", t, None)
        .await
        .expect(500);
    // Nothing to revoke: works without Plaid.
    api.call("DELETE", "/v1/plaid/connection?itemId=none", t, None)
        .await
        .expect(200);
    api.call("DELETE", "/v1/plaid/connection", t, None)
        .await
        .expect(200);

    // With a stored bank, disconnecting must revoke it at Plaid first. Plaid isn't configured
    // here, so that fails, and the bank must still be there afterwards.
    let user_id = api.get("/v1/auth/me", &token).await["user"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let item_id = format!("item-{}", uuid::Uuid::new_v4().simple());
    plaid_repo::save_snapshot(
        &api.db,
        &user_id,
        &ItemSnapshot {
            item_id: &item_id,
            encrypted_access_token: encrypt_plaid_token("access-sandbox-test", PLAID_SECRET)
                .unwrap(),
            institution_name: Some("Test Bank"),
            cursor: None,
            accounts: &[],
            transactions: &[],
            removed_transaction_ids: &[],
            prune_missing_transactions: false,
        },
    )
    .await
    .unwrap();
    api.call(
        "DELETE",
        &format!("/v1/plaid/connection?itemId={item_id}"),
        t,
        None,
    )
    .await
    .expect(500);
    api.call("DELETE", "/v1/plaid/connection", t, None)
        .await
        .expect(500);
    let state = api.get("/v1/plaid/state", &token).await;
    assert_eq!(state["connected"], true);
    find(&state["connections"], "itemId", &item_id);

    plaid_repo::disconnect(&api.db, &user_id, None)
        .await
        .unwrap();
}
