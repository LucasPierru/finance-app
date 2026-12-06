import { Products, type AccountBase, type Transaction } from "plaid";
import { assertPlaidConfigured, normalizePlaidCountryCode, plaidClient } from "@lib/plaid";
import { AppError } from "@lib/errors";
import type { BankAccount, BankConnectionState, BankTransaction, StoredBankState } from "@lib/types";
import {
  clearStoredBankState,
  getBankConnectionState,
  getStoredBankStates,
  upsertStoredBankState,
} from "@repositories/plaid";

function mapAccount(account: AccountBase): BankAccount {
  return {
    accountId: account.account_id,
    name: account.name,
    officialName: account.official_name ?? null,
    mask: account.mask ?? null,
    type: account.type,
    subtype: account.subtype ?? null,
    currentBalance: account.balances.current ?? null,
    availableBalance: account.balances.available ?? null,
    isoCurrencyCode: account.balances.iso_currency_code ?? null,
  };
}

function mapTransaction(transaction: Transaction): BankTransaction {
  const plaidAmount: number = transaction.amount;
  return {
    transactionId: transaction.transaction_id,
    accountId: transaction.account_id,
    date: transaction.date,
    name: transaction.name,
    merchantName: transaction.merchant_name ?? null,
    amount: Math.abs(plaidAmount),
    isoCurrencyCode: transaction.iso_currency_code ?? null,
    category: transaction.category ?? [],
    pending: transaction.pending,
    flow: plaidAmount < 0 ? "income" : "expense",
    personalFinanceCategory: transaction.personal_finance_category?.primary ?? null,
    personalFinanceCategoryDetailed: transaction.personal_finance_category?.detailed ?? null,
    categoryId: null,
    categoryName: null,
    subCategoryId: null,
    subCategoryName: null,
    isInternal: false,
  };
}

function upsertTransactions(existing: BankTransaction[], updates: BankTransaction[]): BankTransaction[] {
  const byId = new Map(existing.map((t) => [t.transactionId, t]));
  for (const t of updates) byId.set(t.transactionId, t);
  return [...byId.values()].sort((a, b) => b.date.localeCompare(a.date));
}

function removeTransactions(existing: BankTransaction[], removedIds: string[]): BankTransaction[] {
  const removedSet = new Set(removedIds);
  return existing.filter((t) => !removedSet.has(t.transactionId));
}

async function fetchAllTransactions(
  accessToken: string,
): Promise<{ cursor: string | null; transactions: BankTransaction[] }> {
  let cursor: string | null = null;
  let hasMore = true;
  let transactions: BankTransaction[] = [];

  while (hasMore) {
    const response = await plaidClient.transactionsSync({
      access_token: accessToken,
      cursor: cursor ?? undefined,
      count: 100,
      options: { include_personal_finance_category: true },
    });
    transactions = transactions.concat(response.data.added.map(mapTransaction));
    cursor = response.data.next_cursor;
    hasMore = response.data.has_more;
  }

  return { cursor, transactions };
}

async function syncStateFromCursor(
  state: StoredBankState,
): Promise<{ nextState: StoredBankState; removedTransactionIds: string[] }> {
  let cursor = state.cursor;
  let hasMore = true;
  let nextTransactions = state.transactions;
  const removedTransactionIds: string[] = [];

  while (hasMore) {
    const response = await plaidClient.transactionsSync({
      access_token: state.accessToken,
      cursor: cursor ?? undefined,
      count: 100,
      options: { include_personal_finance_category: true },
    });

    const added = response.data.added.map(mapTransaction);
    const modified = response.data.modified.map(mapTransaction);
    const removed = response.data.removed.map((entry) => entry.transaction_id);
    removedTransactionIds.push(...removed);

    nextTransactions = upsertTransactions(nextTransactions, [...added, ...modified]);
    nextTransactions = removeTransactions(nextTransactions, removed);

    cursor = response.data.next_cursor;
    hasMore = response.data.has_more;
  }

  const accountsResponse = await plaidClient.accountsBalanceGet({ access_token: state.accessToken });

  return {
    removedTransactionIds,
    nextState: {
      ...state,
      cursor,
      accounts: accountsResponse.data.accounts.map(mapAccount),
      transactions: nextTransactions,
      lastSyncAt: new Date().toISOString(),
    },
  };
}

export async function getConnectionState(userId: string): Promise<BankConnectionState> {
  return getBankConnectionState(userId);
}

export async function createLinkToken(userId: string, countryCodeRaw?: string): Promise<{ linkToken: string }> {
  assertPlaidConfigured();
  const countryCode = normalizePlaidCountryCode(countryCodeRaw);
  const response = await plaidClient.linkTokenCreate({
    user: { client_user_id: userId },
    client_name: "WealthFlow",
    language: "en",
    country_codes: [countryCode],
    products: [Products.Transactions],
  });
  return { linkToken: response.data.link_token };
}

export async function exchangePublicToken(
  userId: string,
  publicTokenRaw: string,
  institutionName: string | null,
): Promise<BankConnectionState> {
  assertPlaidConfigured();
  const publicToken = publicTokenRaw.trim();
  if (!publicToken) throw new AppError(400, "publicToken is required");

  const exchangeResponse = await plaidClient.itemPublicTokenExchange({ public_token: publicToken });

  const [{ cursor, transactions }, accountsResponse] = await Promise.all([
    fetchAllTransactions(exchangeResponse.data.access_token),
    plaidClient.accountsBalanceGet({ access_token: exchangeResponse.data.access_token }),
  ]);

  let state: StoredBankState = {
    accessToken: exchangeResponse.data.access_token,
    itemId: exchangeResponse.data.item_id,
    institutionName,
    cursor,
    lastSyncAt: new Date().toISOString(),
    accounts: accountsResponse.data.accounts.map(mapAccount),
    transactions,
  };

  // Plaid only delivers recent transactions in the initial sync; one additional
  // cursor-based pass captures the full historical set.
  const { nextState, removedTransactionIds } = await syncStateFromCursor(state);
  state = nextState;

  await upsertStoredBankState(userId, state, {
    removedTransactionIds,
    pruneMissingAccounts: true,
    pruneMissingTransactions: true,
  });

  return getBankConnectionState(userId);
}

export async function syncBankData(
  userId: string,
): Promise<{ connectionState: BankConnectionState; syncErrors: string[] }> {
  assertPlaidConfigured();
  const states = await getStoredBankStates(userId);

  if (states.length === 0) {
    throw new AppError(400, "No bank account connected");
  }

  const syncErrors: string[] = [];
  for (const state of states) {
    try {
      const { nextState, removedTransactionIds } = await syncStateFromCursor(state);
      await upsertStoredBankState(userId, nextState, { removedTransactionIds, pruneMissingAccounts: true });
    } catch (err: unknown) {
      const plaidError = (err as { response?: { data?: { error_type?: string; error_code?: string; error_message?: string } } })?.response?.data;
      if (plaidError?.error_type) {
        const msg = `[${plaidError.error_type}/${plaidError.error_code}] ${plaidError.error_message}`;
        console.error(`Plaid sync skipped for item ${state.itemId}: ${msg}`);
        syncErrors.push(`item ${state.itemId}: ${msg}`);
      } else {
        console.error(`Sync DB error for item ${state.itemId}:`, err);
        syncErrors.push(`item ${state.itemId}: internal error`);
      }
    }
  }

  if (syncErrors.length === states.length) {
    throw new AppError(502, `All bank syncs failed: ${syncErrors.join("; ")}`);
  }

  return { connectionState: await getBankConnectionState(userId), syncErrors };
}

export async function disconnectBank(userId: string, itemId?: string): Promise<void> {
  return clearStoredBankState(userId, itemId);
}
