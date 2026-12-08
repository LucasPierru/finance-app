// This file is generated from apps/backend/src/models.rs. Do not edit it by hand.
// Regenerate with: npm run gen:types

export type FinanceEntryType = "income" | "expense";

export type FinanceFrequency = "weekly" | "biweekly" | "monthly" | "yearly";

export type BudgetPeriod = "weekly" | "monthly" | "yearly";

export type SortBy = "date" | "name" | "amount";

export type SortDir = "asc" | "desc";

export type User = { id: string, email: string, name: string | null, birthDate: string | null, 
/**
 * The user finished or dismissed the first-run setup (FIN-FR-65).
 */
onboardingFinished: boolean, };

export type UpdateOnboardingBody = { finished: boolean, };

export type AuthUser = { id: string, email: string, name: string, dateOfBirth: string | null, onboardingFinished: boolean, };

export type AuthTokens = { accessToken: string, refreshToken: string, };

export type RegisterProfile = { email: string, name: string, dateOfBirth: string, };

export type RegisterBody = { email?: string, name?: string, birthDate?: string, };

export type RequestCodeBody = { email?: string, };

export type VerifyCodeBody = { email?: string, code?: string, };

export type RefreshBody = { refreshToken?: string, };

export type LogoutBody = { refreshToken?: string, };

export type SubCategory = { id: string, categoryId: string, type: FinanceEntryType, name: string, keywords: Array<string>, };

export type FinanceCategory = { id: string, type: FinanceEntryType, name: string, keywords: Array<string>, subCategories: Array<SubCategory>, };

export type CategoryRule = { id: string, merchant: string, categoryId: string | null, categoryName: string | null, subCategoryId: string | null, subCategoryName: string | null, 
/**
 * None keeps what the bank says.
 */
flow: FinanceEntryType | null, isInternal: boolean | null, };

export type FinanceItemInput = { id: string, name: string, categoryId?: string, categoryName?: string, amount: number, rawAmount: string, frequency: FinanceFrequency, };

export type FinanceItem = { id: string, name: string, categoryId: string, categoryName: string, amount: number, rawAmount: string, frequency: FinanceFrequency, };

export type FinanceEntry = { type: FinanceEntryType, id: string, name: string, categoryId: string, categoryName: string, amount: number, rawAmount: string, frequency: FinanceFrequency, };

export type InvestmentSettings = { annualReturn: number, years: number, initialAmount: number, dividendYield: number, incomeGrowth: number, expenseGrowth: number, 
/**
 * Financial-independence target in today's dollars; 0 means none.
 */
fiTarget: number, pessimisticReturn: number, optimisticReturn: number, showPessimistic: boolean, showOptimistic: boolean, inflationRate: number, showRealValues: boolean, };

export type FinanceState = { revenues: Array<FinanceEntry>, costs: Array<FinanceEntry>, categories: Array<FinanceCategory>, investmentSettings: InvestmentSettings, };

export type FinanceEntryItem = { id?: string, name?: string, categoryId?: string, categoryName?: string, amount?: number, rawAmount?: string, frequency?: FinanceFrequency, };

export type CreateCategoryBody = { type?: FinanceEntryType, name?: string, };

export type CreateEntryBody = { type?: FinanceEntryType, id?: string, name?: string, categoryId?: string, categoryName?: string, amount?: number, rawAmount?: string, frequency?: FinanceFrequency, };

export type ReplaceEntriesBody = Array<FinanceEntryItem>;

export type UpdateSettingsBody = { annualReturn?: number, years?: number, initialAmount?: number, dividendYield?: number, incomeGrowth?: number, expenseGrowth?: number, fiTarget?: number, pessimisticReturn?: number, optimisticReturn?: number, showPessimistic?: boolean, showOptimistic?: boolean, inflationRate?: number, showRealValues?: boolean, };

export type BankAccount = { accountId: string, name: string, officialName: string | null, mask: string | null, type: string, subtype: string | null, currentBalance: number | null, availableBalance: number | null, isoCurrencyCode: string | null, };

export type BankTransaction = { transactionId: string, accountId: string, date: string, name: string, merchantName: string | null, amount: number, isoCurrencyCode: string | null, 
/**
 * Raw Plaid category array (empty for manual transactions)
 */
category: Array<string>, pending: boolean, 
/**
 * Effective flow direction — always set; user can override via PATCH
 */
flow: FinanceEntryType, 
/**
 * Plaid personal_finance_category primary (e.g. FOOD_AND_DRINK, TRANSFER_IN)
 */
personalFinanceCategory: string | null, 
/**
 * Plaid personal_finance_category detailed (e.g. RESTAURANTS, GROCERIES)
 */
personalFinanceCategoryDetailed: string | null, 
/**
 * User-selected category id (null = auto-detected)
 */
categoryId: string | null, 
/**
 * Resolved name for categoryId
 */
categoryName: string | null, 
/**
 * Optional sub-category under the main category
 */
subCategoryId: string | null, subCategoryName: string | null, 
/**
 * When true, excluded from home-page summary totals
 */
isInternal: boolean, 
/**
 * Set by the server: the transaction moves money between the user's own accounts (a card
 * payment, a loan account entry, ...) and is left out of income and expense totals.
 */
isTransfer: boolean, };

export type CreateManualTransactionBody = { name?: string, date?: string, amount?: number, flow?: FinanceEntryType, categoryId?: string | null, subCategoryId?: string | null, };

export type UpdateTransactionBody = { categoryId?: string | null, subCategoryId?: string | null, flow?: FinanceEntryType, isInternal?: boolean, 
/**
 * When true, apply the same category/flow/isInternal/subCategoryId to similar transactions using fuzzy name matching,
 * and save it as a rule for transactions from that merchant that arrive later.
 */
applyToSimilar?: boolean, };

export type PlaidConnection = { itemId: string, institutionName: string | null, lastSyncAt: string | null, accounts: Array<BankAccount>, 
/**
 * The bank wants the user to sign in again (Plaid ITEM_LOGIN_REQUIRED): it won't sync until
 * they reconnect it through Link's update mode (`itemId` on /v1/plaid/link-token).
 */
loginRequired: boolean, };

export type BankConnectionState = { connected: boolean, 
/**
 * All individual bank connections for the user.
 */
connections: Array<PlaidConnection>, 
/**
 * Convenience: institution name of the first connection (null if none).
 */
institutionName: string | null, 
/**
 * Convenience: most-recent lastSyncAt across all connections.
 */
lastSyncAt: string | null, 
/**
 * All accounts merged across every connection.
 */
accounts: Array<BankAccount>, recentTransactions: Array<BankTransaction>, 
/**
 * Present on /sync responses when one or more bank items failed to sync.
 */
syncErrors?: Array<string>, };

export type CreateLinkTokenBody = { countryCode?: string, 
/**
 * Reconnect this bank (Link's update mode) instead of connecting a new one. Its access token
 * stays the same, so Link's public token isn't exchanged: sync once Link succeeds.
 */
itemId?: string, };

export type LinkTokenResponse = { linkToken: string, };

export type ExchangePublicTokenBody = { publicToken?: string, institutionName?: string, };

export type TransactionFilters = { month?: string, flow?: FinanceEntryType, search?: string, minAmount?: number, maxAmount?: number, categoryId?: string, subCategoryId?: string, 
/**
 * `true`: only transactions counted in income and expense totals; `false`: only the ones
 * left out (transfers and transactions marked internal).
 */
counted?: boolean, 
/**
 * Only counted transactions without a category ("Needs a category").
 */
uncategorized: boolean | undefined, sortBy?: SortBy, sortDir?: SortDir, };

export type CategoryTotal = { category: string, totalAmount: number, };

export type SubCategoryTotal = { categoryId: string | null, subCategoryId: string, subCategoryName: string, totalAmount: number, };

export type DailyTotal = { date: string, totalAmount: number, };

export type TransactionSummary = { totalIncome: number, totalExpenses: number, transferCount: number, expenseTransactionCount: number, 
/**
 * Counted transactions (not transfers or internal) without a category.
 */
uncategorizedCount: number, categoryBreakdown: Array<CategoryTotal>, subCategoryBreakdown: Array<SubCategoryTotal>, dailyExpenseBreakdown: Array<DailyTotal>, };

export type CombinedTransactionSummary = { current: TransactionSummary, previous: TransactionSummary | null, };

export type PagedTransactionsResult = { transactions: Array<BankTransaction>, total: number, page: number, pageSize: number, totalPages: number, };

export type GoalKind = "buffer" | "goal";

export type GoalStatus = "active" | "full" | "done";

export type Budget = { id: string, name: string, categoryId: string | null, categoryName: string | null, amount: number, period: BudgetPeriod, };

export type CreateBudgetBody = { name?: string, categoryId?: string | null, amount?: number, period?: BudgetPeriod, };

export type BudgetPlanItem = { id: string, planId: string, categoryId: string | null, categoryName: string | null, subCategoryId: string | null, subCategoryName: string | null, 
/**
 * The limit (or expected income) per period.
 */
amount: number, period: FinanceFrequency, flow: FinanceEntryType, };

export type BudgetPlan = { id: string, name: string, isFavorite: boolean, items: Array<BudgetPlanItem>, };

export type BudgetPlanItemInput = { categoryId?: string | null, subCategoryId?: string | null, amount?: number, period?: FinanceFrequency, flow?: FinanceEntryType, };

export type CreateBudgetPlanBody = { name?: string, items?: Array<BudgetPlanItemInput>, };

export type GoalCheckIn = { 
/**
 * `YYYY-MM`.
 */
month: string, amount: number, };

export type Goal = { id: string, kind: GoalKind, name: string, targetAmount: number, savedAmount: number, 
/**
 * Buffers: the monthly contribution.
 */
monthlyAmount: number | null, 
/**
 * Goals: the month to have the money by, as `YYYY-MM-DD` (the first of the month).
 */
targetDate: string | null, 
/**
 * Whether the monthly amount is taken out of the budget's income.
 */
countsInBudget: boolean, status: GoalStatus, 
/**
 * What to put aside this month, from what was saved before it. Buffer: the contribution,
 * capped at what is missing. Goal: what is missing spread over the months left.
 */
monthlyNeed: number, 
/**
 * This month's check-in answer, if given.
 */
thisMonth: number | null, 
/**
 * What the budget sets aside for it this month: the answer if given, else the need.
 * 0 when it doesn't count in the budget.
 */
budgetAmount: number, 
/**
 * Check-in answers, newest first (the last 12 months).
 */
checkIns: Array<GoalCheckIn>, };

export type SaveGoalBody = { kind?: GoalKind, name?: string, targetAmount?: number, savedAmount?: number, 
/**
 * Buffers: the monthly contribution.
 */
monthlyAmount?: number | null, 
/**
 * Goals: `YYYY-MM` or `YYYY-MM-DD`; stored as the first of that month.
 */
targetDate?: string | null, 
/**
 * Defaults to true.
 */
countsInBudget?: boolean, };

export type GoalCheckInBody = { amount?: number, };

export type NetWorthAccount = { accountId: string, name: string, institutionName: string | null, mask: string | null, 
/**
 * Plaid's type: depository, investment, credit, loan...
 */
type: string, subtype: string | null, balance: number, 
/**
 * Credit cards and loans are subtracted.
 */
isDebt: boolean, isoCurrencyCode: string | null, 
/**
 * When its bank last synced (ISO 8601).
 */
syncedAt: string | null, };

export type ManualAsset = { id: string, name: string, isDebt: boolean, value: number, 
/**
 * `YYYY-MM-DD`
 */
valueDate: string, };

export type ManualAssetBody = { name: string, isDebt: boolean, 
/**
 * Checked by the service: a finite amount of 0 or more.
 */
value: number, 
/**
 * `YYYY-MM-DD`; today when left out.
 */
valueDate?: string, };

export type NetWorthPoint = { 
/**
 * `YYYY-MM-DD`
 */
date: string, assets: number, debts: number, total: number, };

export type NetWorth = { total: number, assets: number, debts: number, accounts: Array<NetWorthAccount>, manual: Array<ManualAsset>, 
/**
 * One point a day over the range, from the first day with any data.
 */
history: Array<NetWorthPoint>, };

export type UpdateBudgetBody = CreateBudgetBody;

export type UpdateBudgetPlanBody = CreateBudgetPlanBody;
