import { AppError } from "@lib/errors";
import { parseCategoryBody, parseCreateEntry, parseEntry, parseEntryTypeQuery } from "@lib/finance-input";
import type {
  BankTransaction,
  CreateCategoryBody,
  CreateEntryBody,
  CreateManualTransactionBody,
  FinanceCategory,
  FinanceEntry,
  FinanceEntryType,
  FinanceItem,
  FinanceItemInput,
  PagedTransactionsResult,
  ReplaceEntriesBody,
  TransactionFilters,
  TransactionSummary,
  UpdateTransactionBody,
} from "@finance-app/shared-types";
import {
  createCategory,
  getCategoryById,
  getCategoryByKeyword,
  getCategoryByName,
  getCategories as getCategoriesFromRepo,
} from "@repositories/categories";
import {
  createFinanceEntry,
  getFinanceEntries,
  replaceFinanceEntries,
  type ResolvedEntry,
} from "@repositories/entries";
import {
  bulkUpdateTransactionsByMerchant,
  createManualTransaction,
  deleteTransaction,
  getPagedTransactions,
  getTransactionSummary,
  updateTransactionOverride,
} from "@repositories/plaid";

function parseFilters(query: Record<string, string>): TransactionFilters {
  const { month, flow, search, minAmount, maxAmount, categoryId, subCategoryId, sortBy, sortDir } = query;
  const filters: TransactionFilters = {};

  if (month && /^\d{4}-\d{2}$/.test(month)) filters.month = month;
  if (flow === "income" || flow === "expense") filters.flow = flow;
  if (search) filters.search = search.trim().slice(0, 200);
  if (minAmount) {
    const n = parseFloat(minAmount);
    if (!Number.isNaN(n) && n >= 0) filters.minAmount = n;
  }
  if (maxAmount) {
    const n = parseFloat(maxAmount);
    if (!Number.isNaN(n) && n >= 0) filters.maxAmount = n;
  }
  if (categoryId) filters.categoryId = categoryId;
  if (subCategoryId) filters.subCategoryId = subCategoryId;
  if (sortBy === "date" || sortBy === "name" || sortBy === "amount") filters.sortBy = sortBy;
  if (sortDir === "asc" || sortDir === "desc") filters.sortDir = sortDir;

  return filters;
}

export function currentMonthKey(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}`;
}

export function isPastMonth(month: string | undefined): boolean {
  return typeof month === "string" && /^\d{4}-\d{2}$/.test(month) && month < currentMonthKey();
}

async function resolveEntryCategory(
  type: FinanceEntryType,
  entry: FinanceItemInput,
  cache: Map<string, FinanceCategory>,
): Promise<{ categoryId: string; categoryName: string }> {
  if (entry.categoryId) {
    const key = `id:${entry.categoryId}`;
    const cached = cache.get(key);
    if (cached) return { categoryId: cached.id, categoryName: cached.name };

    const cat = await getCategoryById(entry.categoryId, type);
    if (!cat) throw new AppError(400, "Unknown categoryId for finance item");
    cache.set(key, cat);
    cache.set(`name:${type}:${cat.name.toLowerCase()}`, cat);
    return { categoryId: cat.id, categoryName: cat.name };
  }

  const name = entry.categoryName?.trim();
  if (!name) throw new AppError(400, "Finance item category is required");

  const key = `name:${type}:${name.toLowerCase()}`;
  const cached = cache.get(key);
  if (cached) return { categoryId: cached.id, categoryName: cached.name };

  const found = (await getCategoryByName(name, type)) ?? (await getCategoryByKeyword(name, type));
  if (found) {
    cache.set(key, found);
    cache.set(`id:${found.id}`, found);
    return { categoryId: found.id, categoryName: found.name };
  }

  const created = await createCategory(type, name);
  cache.set(key, created);
  cache.set(`id:${created.id}`, created);
  return { categoryId: created.id, categoryName: created.name };
}

// ── Categories ────────────────────────────────────────────────────────────────

export async function getCategories(): Promise<FinanceCategory[]> {
  return getCategoriesFromRepo();
}

export async function addCategory(body: CreateCategoryBody): Promise<FinanceCategory> {
  const { type, name } = parseCategoryBody(body);
  const trimmed = name.trim();
  if (!trimmed) throw new AppError(400, "Category name is required");
  const existing = await getCategoryByName(trimmed, type);
  return existing ?? createCategory(type, trimmed);
}

// ── Recurring finance entries (revenues / costs) ──────────────────────────────

export async function getEntries(userId: string, typeQuery?: string): Promise<FinanceEntry[]> {
  const type = parseEntryTypeQuery(typeQuery);
  return getFinanceEntries(userId, type);
}

export async function addEntry(userId: string, body: CreateEntryBody): Promise<FinanceItem> {
  const { type, id, name, categoryId, categoryName, amount, rawAmount, frequency } = parseCreateEntry(body);
  const { categoryId: resolvedCategoryId, categoryName: resolvedCategoryName } = await resolveEntryCategory(
    type,
    { id: id ?? "", name, categoryId, categoryName, amount, rawAmount, frequency },
    new Map(),
  );
  return createFinanceEntry(userId, type, {
    id,
    name,
    categoryId: resolvedCategoryId,
    categoryName: resolvedCategoryName,
    amount,
    rawAmount,
    frequency,
  });
}

export async function replaceRevenues(userId: string, body: ReplaceEntriesBody): Promise<FinanceItem[]> {
  const entries = Array.isArray(body) ? body.map(parseEntry) : [];
  const cache = new Map<string, FinanceCategory>();
  const resolved: ResolvedEntry[] = [];
  for (const entry of entries) {
    const { categoryId, categoryName } = await resolveEntryCategory("income", entry, cache);
    resolved.push({ id: entry.id, name: entry.name, categoryId, categoryName, amount: entry.amount, rawAmount: entry.rawAmount, frequency: entry.frequency });
  }
  return replaceFinanceEntries(userId, "income", resolved);
}

export async function replaceCosts(userId: string, body: ReplaceEntriesBody): Promise<FinanceItem[]> {
  const entries = Array.isArray(body) ? body.map(parseEntry) : [];
  const cache = new Map<string, FinanceCategory>();
  const resolved: ResolvedEntry[] = [];
  for (const entry of entries) {
    const { categoryId, categoryName } = await resolveEntryCategory("expense", entry, cache);
    resolved.push({ id: entry.id, name: entry.name, categoryId, categoryName, amount: entry.amount, rawAmount: entry.rawAmount, frequency: entry.frequency });
  }
  return replaceFinanceEntries(userId, "expense", resolved);
}

// ── Transaction CRUD ──────────────────────────────────────────────────────────

export async function getSummary(userId: string, query: Record<string, string>): Promise<TransactionSummary> {
  return getTransactionSummary(userId, parseFilters(query));
}

export async function listTransactions(
  userId: string,
  query: Record<string, string>,
): Promise<PagedTransactionsResult> {
  const { page: pageStr, pageSize: pageSizeStr, ...filterQuery } = query;
  const page = Math.max(1, parseInt(pageStr ?? "1", 10) || 1);
  const pageSize = Math.min(100, Math.max(1, parseInt(pageSizeStr ?? "20", 10) || 20));
  return getPagedTransactions(userId, parseFilters(filterQuery), page, pageSize);
}

export async function addTransaction(userId: string, body: CreateManualTransactionBody): Promise<BankTransaction> {
  const { name, date, amount, flow, categoryId, subCategoryId } = body;

  const trimmedName = String(name ?? "").trim();
  if (!trimmedName) throw new AppError(400, "name is required");

  if (!date || !/^\d{4}-\d{2}-\d{2}$/.test(String(date))) {
    throw new AppError(400, "date must be YYYY-MM-DD");
  }

  const parsedAmount = parseFloat(String(amount ?? ""));
  if (Number.isNaN(parsedAmount) || parsedAmount < 0) {
    throw new AppError(400, "amount must be a non-negative number");
  }

  if (flow !== "income" && flow !== "expense") {
    throw new AppError(400, "flow must be 'income' or 'expense'");
  }

  return createManualTransaction(userId, {
    name: trimmedName,
    date: String(date),
    amount: parsedAmount,
    flow,
    categoryId: categoryId ?? null,
    subCategoryId: subCategoryId ?? null,
  });
}

export async function patchTransaction(
  userId: string,
  id: string,
  body: UpdateTransactionBody,
): Promise<BankTransaction> {
  const { categoryId, subCategoryId, flow, applyToSimilar, isInternal } = body;

  if (flow !== undefined && flow !== "income" && flow !== "expense") {
    throw new AppError(400, "flow must be 'income' or 'expense'");
  }

  if (applyToSimilar) {
    await bulkUpdateTransactionsByMerchant(userId, id, categoryId, flow, isInternal, subCategoryId);
  }

  return updateTransactionOverride(userId, id, categoryId, flow, isInternal, subCategoryId);
}

export async function removeTransaction(userId: string, id: string): Promise<void> {
  return deleteTransaction(userId, id);
}
