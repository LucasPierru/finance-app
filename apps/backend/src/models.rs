//! The API contract: every type sent to or received from the frontend.
//!
//! This file is the single source of truth. `cargo run --bin export-types` writes the matching
//! TypeScript to `packages/shared-types/src/index.ts`, and the `typescript_bindings_are_up_to_date`
//! test fails if someone changes a type here without regenerating.
//!
//! Field names are snake_case in Rust and camelCase in JSON (`#[serde(rename_all = "camelCase")]`).
//! `Option<T>` becomes `T | null` in TypeScript; with `#[ts(optional)]` it becomes `field?: T`.

use serde::{Deserialize, Deserializer, Serialize};
use ts_rs::TS;

use crate::error::{AppError, AppResult};

// ── Enums ─────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FinanceEntryType {
    Income,
    Expense,
}

impl FinanceEntryType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Income => "income",
            Self::Expense => "expense",
        }
    }

    /// Converts a value read from the database.
    pub fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "income" => Ok(Self::Income),
            "expense" => Ok(Self::Expense),
            other => Err(AppError::internal(format!(
                "unexpected entry type in database: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum FinanceFrequency {
    Weekly,
    Biweekly,
    Monthly,
    Yearly,
}

impl FinanceFrequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Weekly => "weekly",
            Self::Biweekly => "biweekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }

    pub fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "weekly" => Ok(Self::Weekly),
            "biweekly" => Ok(Self::Biweekly),
            "monthly" => Ok(Self::Monthly),
            "yearly" => Ok(Self::Yearly),
            other => Err(AppError::internal(format!(
                "unexpected frequency in database: {other}"
            ))),
        }
    }
}

/// A buffer fund or a savings goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum GoalKind {
    /// A fund for small unplanned costs (a broken chair): a monthly contribution until it is full.
    Buffer,
    /// Saving for a planned purchase by a target month: the monthly amount is computed.
    Goal,
}

impl GoalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Buffer => "buffer",
            Self::Goal => "goal",
        }
    }

    pub fn from_db(value: &str) -> AppResult<Self> {
        match value {
            "buffer" => Ok(Self::Buffer),
            "goal" => Ok(Self::Goal),
            other => Err(AppError::internal(format!(
                "unexpected goal kind in database: {other}"
            ))),
        }
    }
}

/// Where a goal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum GoalStatus {
    /// Still being saved for.
    Active,
    /// A buffer fund that is full: paused until money is taken out.
    Full,
    /// A savings goal that is reached.
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum BudgetPeriod {
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    Date,
    Name,
    Amount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SortDir {
    Asc,
    Desc,
}

// ── Net worth ─────────────────────────────────────────────────────────────────

/// A bank account's part of net worth.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthAccount {
    pub account_id: String,
    pub name: String,
    pub institution_name: Option<String>,
    pub mask: Option<String>,
    /// Plaid's type: depository, investment, credit, loan...
    #[serde(rename = "type")]
    #[ts(rename = "type")]
    pub kind: String,
    pub subtype: Option<String>,
    pub balance: f64,
    /// Credit cards and loans are subtracted.
    pub is_debt: bool,
    pub iso_currency_code: Option<String>,
    /// When its bank last synced (ISO 8601).
    pub synced_at: Option<String>,
}

/// Something the bank connection doesn't cover, with its value on a date (FIN-FR-52).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ManualAsset {
    pub id: String,
    pub name: String,
    pub is_debt: bool,
    pub value: f64,
    /// `YYYY-MM-DD`
    pub value_date: String,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ManualAssetBody {
    pub name: String,
    #[serde(default)]
    pub is_debt: bool,
    /// Checked by the service: a finite amount of 0 or more.
    #[serde(default, deserialize_with = "number_or_string")]
    #[ts(type = "number")]
    pub value: Option<f64>,
    /// `YYYY-MM-DD`; today when left out.
    #[ts(optional)]
    pub value_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthPoint {
    /// `YYYY-MM-DD`
    pub date: String,
    pub assets: f64,
    pub debts: f64,
    pub total: f64,
}

/// `GET /v1/net-worth?range=month|year|all` (FIN-FR-50, FIN-FR-51).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct NetWorth {
    pub total: f64,
    pub assets: f64,
    pub debts: f64,
    pub accounts: Vec<NetWorthAccount>,
    pub manual: Vec<ManualAsset>,
    /// One point a day over the range, from the first day with any data.
    pub history: Vec<NetWorthPoint>,
}

// ── Users and auth ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: Option<String>,
    pub birth_date: Option<String>,
    /// The user finished or dismissed the first-run setup (FIN-FR-65).
    pub onboarding_finished: bool,
}

/// `PUT /v1/user/onboarding`: finish (or reopen) the first-run setup.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOnboardingBody {
    pub finished: bool,
}

/// The user shape the frontend works with (derived from `User`).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AuthUser {
    pub id: String,
    pub email: String,
    pub name: String,
    pub date_of_birth: Option<String>,
    pub onboarding_finished: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AuthTokens {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterProfile {
    pub email: String,
    pub name: String,
    pub date_of_birth: String,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RegisterBody {
    #[ts(optional)]
    pub email: Option<String>,
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub birth_date: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
pub struct RequestCodeBody {
    #[ts(optional)]
    pub email: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
pub struct VerifyCodeBody {
    #[ts(optional)]
    pub email: Option<String>,
    #[ts(optional)]
    pub code: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RefreshBody {
    #[ts(optional)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LogoutBody {
    #[ts(optional)]
    pub refresh_token: Option<String>,
}

// ── Categories and recurring entries ──────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SubCategory {
    pub id: String,
    pub category_id: String,
    #[serde(rename = "type")]
    pub kind: FinanceEntryType,
    pub name: String,
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinanceCategory {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: FinanceEntryType,
    pub name: String,
    pub keywords: Vec<String>,
    pub sub_categories: Vec<SubCategory>,
}

/// Saved by "Also change similar transactions": transactions that arrive later from a merchant
/// similar to `merchant` get this category, sub-category, flow and transfer flag.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRule {
    pub id: String,
    pub merchant: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub sub_category_id: Option<String>,
    pub sub_category_name: Option<String>,
    /// None keeps what the bank says.
    pub flow: Option<FinanceEntryType>,
    pub is_internal: Option<bool>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinanceItemInput {
    pub id: String,
    pub name: String,
    #[ts(optional)]
    pub category_id: Option<String>,
    #[ts(optional)]
    pub category_name: Option<String>,
    pub amount: f64,
    pub raw_amount: String,
    pub frequency: FinanceFrequency,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinanceItem {
    pub id: String,
    pub name: String,
    pub category_id: String,
    pub category_name: String,
    pub amount: f64,
    pub raw_amount: String,
    pub frequency: FinanceFrequency,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct FinanceEntry {
    #[serde(flatten)]
    pub item: FinanceItem,
    #[serde(rename = "type")]
    pub kind: FinanceEntryType,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InvestmentSettings {
    pub annual_return: f64,
    pub years: f64,
    pub initial_amount: f64,
    pub dividend_yield: f64,
    pub income_growth: f64,
    pub expense_growth: f64,
    /// Financial-independence target in today's dollars; 0 means none.
    pub fi_target: f64,
    pub pessimistic_return: f64,
    pub optimistic_return: f64,
    pub show_pessimistic: bool,
    pub show_optimistic: bool,
    pub inflation_rate: f64,
    pub show_real_values: bool,
}

impl Default for InvestmentSettings {
    fn default() -> Self {
        Self {
            annual_return: 7.0,
            years: 20.0,
            initial_amount: 0.0,
            dividend_yield: 2.0,
            income_growth: 2.0,
            expense_growth: 2.0,
            fi_target: 0.0,
            pessimistic_return: 4.0,
            optimistic_return: 10.0,
            show_pessimistic: true,
            show_optimistic: true,
            inflation_rate: 3.0,
            show_real_values: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinanceState {
    pub revenues: Vec<FinanceEntry>,
    pub costs: Vec<FinanceEntry>,
    pub categories: Vec<FinanceCategory>,
    pub investment_settings: InvestmentSettings,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct FinanceEntryItem {
    #[ts(optional)]
    pub id: Option<String>,
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub category_id: Option<String>,
    #[ts(optional)]
    pub category_name: Option<String>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub amount: Option<f64>,
    #[ts(optional)]
    pub raw_amount: Option<String>,
    #[ts(optional)]
    pub frequency: Option<FinanceFrequency>,
}

#[derive(Debug, Default, Deserialize, TS)]
pub struct CreateCategoryBody {
    #[ts(optional)]
    #[serde(rename = "type")]
    pub kind: Option<FinanceEntryType>,
    #[ts(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateEntryBody {
    #[ts(optional)]
    #[serde(rename = "type")]
    pub kind: Option<FinanceEntryType>,
    #[ts(optional)]
    pub id: Option<String>,
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub category_id: Option<String>,
    #[ts(optional)]
    pub category_name: Option<String>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub amount: Option<f64>,
    #[ts(optional)]
    pub raw_amount: Option<String>,
    #[ts(optional)]
    pub frequency: Option<FinanceFrequency>,
}

#[derive(Debug, Default, Deserialize, TS)]
pub struct ReplaceEntriesBody(pub Vec<FinanceEntryItem>);

/// Same fields as `InvestmentSettings`, all optional on the wire. The first six are required; the
/// projection-page fields keep their saved value when left out.
#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSettingsBody {
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub annual_return: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub years: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub initial_amount: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub dividend_yield: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub income_growth: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub expense_growth: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub fi_target: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub pessimistic_return: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub optimistic_return: Option<f64>,
    #[ts(optional)]
    #[serde(default)]
    pub show_pessimistic: Option<bool>,
    #[ts(optional)]
    #[serde(default)]
    pub show_optimistic: Option<bool>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub inflation_rate: Option<f64>,
    #[ts(optional)]
    #[serde(default)]
    pub show_real_values: Option<bool>,
}

// ── Banking ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BankAccount {
    pub account_id: String,
    pub name: String,
    pub official_name: Option<String>,
    pub mask: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub subtype: Option<String>,
    pub current_balance: Option<f64>,
    pub available_balance: Option<f64>,
    pub iso_currency_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BankTransaction {
    pub transaction_id: String,
    pub account_id: String,
    pub date: String,
    pub name: String,
    pub merchant_name: Option<String>,
    pub amount: f64,
    pub iso_currency_code: Option<String>,
    /// Raw Plaid category array (empty for manual transactions)
    pub category: Vec<String>,
    pub pending: bool,
    /// Effective flow direction — always set; user can override via PATCH
    pub flow: FinanceEntryType,
    /// Plaid personal_finance_category primary (e.g. FOOD_AND_DRINK, TRANSFER_IN)
    pub personal_finance_category: Option<String>,
    /// Plaid personal_finance_category detailed (e.g. RESTAURANTS, GROCERIES)
    pub personal_finance_category_detailed: Option<String>,
    /// User-selected category id (null = auto-detected)
    pub category_id: Option<String>,
    /// Resolved name for categoryId
    pub category_name: Option<String>,
    /// Optional sub-category under the main category
    pub sub_category_id: Option<String>,
    pub sub_category_name: Option<String>,
    /// When true, excluded from home-page summary totals
    pub is_internal: bool,
    /// Set by the server: the transaction moves money between the user's own accounts (a card
    /// payment, a loan account entry, ...) and is left out of income and expense totals.
    pub is_transfer: bool,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateManualTransactionBody {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub date: Option<String>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub amount: Option<f64>,
    #[ts(optional)]
    pub flow: Option<FinanceEntryType>,
    #[ts(optional = nullable)]
    pub category_id: Option<String>,
    #[ts(optional = nullable)]
    pub sub_category_id: Option<String>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct UpdateTransactionBody {
    #[ts(optional = nullable)]
    pub category_id: Option<String>,
    #[ts(optional = nullable)]
    pub sub_category_id: Option<String>,
    #[ts(optional)]
    pub flow: Option<FinanceEntryType>,
    #[ts(optional)]
    pub is_internal: Option<bool>,
    /// When true, apply the same category/flow/isInternal/subCategoryId to similar transactions using fuzzy name matching,
    /// and save it as a rule for transactions from that merchant that arrive later.
    #[ts(optional)]
    pub apply_to_similar: Option<bool>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PlaidConnection {
    pub item_id: String,
    pub institution_name: Option<String>,
    pub last_sync_at: Option<String>,
    pub accounts: Vec<BankAccount>,
    /// The bank wants the user to sign in again (Plaid ITEM_LOGIN_REQUIRED): it won't sync until
    /// they reconnect it through Link's update mode (`itemId` on /v1/plaid/link-token).
    pub login_required: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BankConnectionState {
    pub connected: bool,
    /// All individual bank connections for the user.
    pub connections: Vec<PlaidConnection>,
    /// Convenience: institution name of the first connection (null if none).
    pub institution_name: Option<String>,
    /// Convenience: most-recent lastSyncAt across all connections.
    pub last_sync_at: Option<String>,
    /// All accounts merged across every connection.
    pub accounts: Vec<BankAccount>,
    pub recent_transactions: Vec<BankTransaction>,
    /// Present on /sync responses when one or more bank items failed to sync.
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_errors: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateLinkTokenBody {
    #[ts(optional)]
    pub country_code: Option<String>,
    /// Reconnect this bank (Link's update mode) instead of connecting a new one. Its access token
    /// stays the same, so Link's public token isn't exchanged: sync once Link succeeds.
    #[ts(optional)]
    pub item_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct LinkTokenResponse {
    pub link_token: String,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ExchangePublicTokenBody {
    #[ts(optional)]
    pub public_token: Option<String>,
    #[ts(optional)]
    pub institution_name: Option<String>,
}

// ── Transactions ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionFilters {
    #[ts(optional)]
    pub month: Option<String>,
    #[ts(optional)]
    pub flow: Option<FinanceEntryType>,
    #[ts(optional)]
    pub search: Option<String>,
    #[ts(optional)]
    pub min_amount: Option<f64>,
    #[ts(optional)]
    pub max_amount: Option<f64>,
    #[ts(optional)]
    pub category_id: Option<String>,
    #[ts(optional)]
    pub sub_category_id: Option<String>,
    /// `true`: only transactions counted in income and expense totals; `false`: only the ones
    /// left out (transfers and transactions marked internal).
    #[ts(optional)]
    pub counted: Option<bool>,
    /// Only counted transactions without a category ("Needs a category").
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(type = "boolean | undefined")]
    pub uncategorized: bool,
    #[ts(optional)]
    pub sort_by: Option<SortBy>,
    #[ts(optional)]
    pub sort_dir: Option<SortDir>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CategoryTotal {
    pub category: String,
    pub total_amount: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SubCategoryTotal {
    pub category_id: Option<String>,
    pub sub_category_id: String,
    pub sub_category_name: String,
    pub total_amount: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DailyTotal {
    pub date: String,
    pub total_amount: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TransactionSummary {
    pub total_income: f64,
    pub total_expenses: f64,
    #[ts(type = "number")]
    pub transfer_count: i64,
    #[ts(type = "number")]
    pub expense_transaction_count: i64,
    /// Counted transactions (not transfers or internal) without a category.
    #[ts(type = "number")]
    pub uncategorized_count: i64,
    pub category_breakdown: Vec<CategoryTotal>,
    pub sub_category_breakdown: Vec<SubCategoryTotal>,
    pub daily_expense_breakdown: Vec<DailyTotal>,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct CombinedTransactionSummary {
    pub current: TransactionSummary,
    pub previous: Option<TransactionSummary>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct PagedTransactionsResult {
    pub transactions: Vec<BankTransaction>,
    #[ts(type = "number")]
    pub total: i64,
    #[ts(type = "number")]
    pub page: i64,
    #[ts(type = "number")]
    pub page_size: i64,
    #[ts(type = "number")]
    pub total_pages: i64,
}

// ── Budgets ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub id: String,
    pub name: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub amount: f64,
    pub period: BudgetPeriod,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct CreateBudgetBody {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional = nullable)]
    pub category_id: Option<String>,
    #[ts(optional)]
    pub amount: Option<f64>,
    #[ts(optional)]
    pub period: Option<BudgetPeriod>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetPlanItem {
    pub id: String,
    pub plan_id: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub sub_category_id: Option<String>,
    pub sub_category_name: Option<String>,
    /// The limit (or expected income) per period.
    pub amount: f64,
    pub period: FinanceFrequency,
    pub flow: FinanceEntryType,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetPlan {
    pub id: String,
    pub name: String,
    pub is_favorite: bool,
    pub items: Vec<BudgetPlanItem>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BudgetPlanItemInput {
    #[ts(optional = nullable)]
    pub category_id: Option<String>,
    #[ts(optional = nullable)]
    pub sub_category_id: Option<String>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub amount: Option<f64>,
    #[ts(optional)]
    pub period: Option<FinanceFrequency>,
    #[ts(optional)]
    pub flow: Option<FinanceEntryType>,
}

#[derive(Debug, Default, Deserialize, TS)]
pub struct CreateBudgetPlanBody {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub items: Option<Vec<BudgetPlanItemInput>>,
}

// ── Goals (buffer funds and savings goals) ────────────────────────────────────

/// A month's check-in answer: what was put aside that month.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GoalCheckIn {
    /// `YYYY-MM`.
    pub month: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub kind: GoalKind,
    pub name: String,
    pub target_amount: f64,
    pub saved_amount: f64,
    /// Buffers: the monthly contribution.
    pub monthly_amount: Option<f64>,
    /// Goals: the month to have the money by, as `YYYY-MM-DD` (the first of the month).
    pub target_date: Option<String>,
    /// Whether the monthly amount is taken out of the budget's income.
    pub counts_in_budget: bool,
    pub status: GoalStatus,
    /// What to put aside this month, from what was saved before it. Buffer: the contribution,
    /// capped at what is missing. Goal: what is missing spread over the months left.
    pub monthly_need: f64,
    /// This month's check-in answer, if given.
    pub this_month: Option<f64>,
    /// What the budget sets aside for it this month: the answer if given, else the need.
    /// 0 when it doesn't count in the budget.
    pub budget_amount: f64,
    /// Check-in answers, newest first (the last 12 months).
    pub check_ins: Vec<GoalCheckIn>,
}

#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SaveGoalBody {
    #[ts(optional)]
    pub kind: Option<GoalKind>,
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub target_amount: Option<f64>,
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub saved_amount: Option<f64>,
    /// Buffers: the monthly contribution.
    #[ts(optional = nullable)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub monthly_amount: Option<f64>,
    /// Goals: `YYYY-MM` or `YYYY-MM-DD`; stored as the first of that month.
    #[ts(optional = nullable)]
    pub target_date: Option<String>,
    /// Defaults to true.
    #[ts(optional)]
    pub counts_in_budget: Option<bool>,
}

/// The answer to this month's check-in: what was put aside (0 for nothing this month).
#[derive(Debug, Default, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct GoalCheckInBody {
    #[ts(optional)]
    #[serde(default, deserialize_with = "number_or_string")]
    pub amount: Option<f64>,
}

// ── Lenient number parsing ────────────────────────────────────────────────────

/// Accepts `12.5`, `"12.5"` or `null`. A string that isn't a number becomes NaN, so the usual
/// "must be a number" validation reports it instead of a cryptic parse error.
fn number_or_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumberLike {
        Number(f64),
        Text(String),
    }

    Ok(match Option::<NumberLike>::deserialize(deserializer)? {
        None => None,
        Some(NumberLike::Number(n)) => Some(n),
        Some(NumberLike::Text(s)) => Some(s.trim().parse().unwrap_or(f64::NAN)),
    })
}

// ── TypeScript generation ─────────────────────────────────────────────────────

/// Builds the contents of `packages/shared-types/src/index.ts`.
pub fn typescript_bindings() -> String {
    let mut out = String::from(
        "// This file is generated from apps/backend/src/models.rs. Do not edit it by hand.\n\
         // Regenerate with: npm run gen:types\n\n",
    );

    macro_rules! export {
        ($($ty:ty),* $(,)?) => {
            $(
                out.push_str("export ");
                out.push_str(&<$ty as TS>::decl());
                out.push_str("\n\n");
            )*
        };
    }

    export!(
        FinanceEntryType,
        FinanceFrequency,
        BudgetPeriod,
        SortBy,
        SortDir,
        User,
        UpdateOnboardingBody,
        AuthUser,
        AuthTokens,
        RegisterProfile,
        RegisterBody,
        RequestCodeBody,
        VerifyCodeBody,
        RefreshBody,
        LogoutBody,
        SubCategory,
        FinanceCategory,
        CategoryRule,
        FinanceItemInput,
        FinanceItem,
        FinanceEntry,
        InvestmentSettings,
        FinanceState,
        FinanceEntryItem,
        CreateCategoryBody,
        CreateEntryBody,
        ReplaceEntriesBody,
        UpdateSettingsBody,
        BankAccount,
        BankTransaction,
        CreateManualTransactionBody,
        UpdateTransactionBody,
        PlaidConnection,
        BankConnectionState,
        CreateLinkTokenBody,
        LinkTokenResponse,
        ExchangePublicTokenBody,
        TransactionFilters,
        CategoryTotal,
        SubCategoryTotal,
        DailyTotal,
        TransactionSummary,
        CombinedTransactionSummary,
        PagedTransactionsResult,
        GoalKind,
        GoalStatus,
        Budget,
        CreateBudgetBody,
        BudgetPlanItem,
        BudgetPlan,
        BudgetPlanItemInput,
        CreateBudgetPlanBody,
        GoalCheckIn,
        Goal,
        SaveGoalBody,
        GoalCheckInBody,
        NetWorthAccount,
        ManualAsset,
        ManualAssetBody,
        NetWorthPoint,
        NetWorth,
    );

    out.push_str("export type UpdateBudgetBody = CreateBudgetBody;\n\n");
    out.push_str("export type UpdateBudgetPlanBody = CreateBudgetPlanBody;\n");
    out
}

pub const TYPESCRIPT_BINDINGS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../packages/shared-types/src/index.ts"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typescript_bindings_are_up_to_date() {
        let on_disk = std::fs::read_to_string(TYPESCRIPT_BINDINGS_PATH).unwrap_or_default();
        assert!(
            on_disk.replace("\r\n", "\n") == typescript_bindings(),
            "packages/shared-types/src/index.ts is out of date: run `npm run gen:types`"
        );
    }

    #[test]
    fn numbers_may_arrive_as_strings() {
        let body: CreateEntryBody = serde_json::from_str(r#"{"amount": "12.5"}"#).unwrap();
        assert_eq!(body.amount, Some(12.5));
        let body: CreateEntryBody = serde_json::from_str(r#"{"amount": 3}"#).unwrap();
        assert_eq!(body.amount, Some(3.0));
        let body: CreateEntryBody = serde_json::from_str(r#"{"amount": "abc"}"#).unwrap();
        assert!(body.amount.is_some_and(f64::is_nan));
        let body: CreateEntryBody = serde_json::from_str(r#"{}"#).unwrap();
        assert_eq!(body.amount, None);
    }
}
