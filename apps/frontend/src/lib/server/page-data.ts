import type { FinanceStatePayload } from "#lib/stores/finance.ts";
import { httpGetFinanceState, httpGetFinanceCategories } from "#lib/requests/finance.ts";
import { httpGetPlaidState } from "#lib/requests/plaid.ts";
import { normalizeInvestmentSettings } from "#lib/utils/investment-settings.ts";

type EntryFrequency = "weekly" | "biweekly" | "monthly" | "yearly";

type FinanceEntry = {
  id?: string;
  name?: string;
  category?: string;
  categoryName?: string;
  categoryId?: string;
  amount?: number;
  rawAmount?: string;
  frequency?: EntryFrequency;
  type?: string;
};


function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isEntryFrequency(value: unknown): value is EntryFrequency {
  return value === "weekly" || value === "biweekly" || value === "monthly" || value === "yearly";
}

function normalizeEntry(entry: FinanceEntry): FinanceStatePayload["revenues"][number] {
  const amount = Number(entry.amount);
  const category = entry.categoryName ?? entry.category ?? "Uncategorized";

  return {
    id: entry.id ?? crypto.randomUUID(),
    name: (entry.name ?? "Untitled").trim() || "Untitled",
    category: category.trim() || "Uncategorized",
    categoryId: entry.categoryId,
    amount: Number.isFinite(amount) ? amount : 0,
    rawAmount: String(entry.rawAmount ?? entry.amount ?? "0").trim() || "0",
    frequency: isEntryFrequency(entry.frequency) ? entry.frequency : "monthly",
  };
}


function pickEntries(payload: unknown): FinanceEntry[] {
  if (Array.isArray(payload)) {
    return payload as FinanceEntry[];
  }

  if (!isObject(payload)) {
    return [];
  }

  const directEntries = payload.entries;
  if (Array.isArray(directEntries)) {
    return directEntries as FinanceEntry[];
  }

  const dataEntries = payload.data;
  if (Array.isArray(dataEntries)) {
    return dataEntries as FinanceEntry[];
  }

  return [];
}

function splitEntries(entries: FinanceEntry[]): Pick<FinanceStatePayload, "revenues" | "costs"> {
  const revenues: FinanceStatePayload["revenues"] = [];
  const costs: FinanceStatePayload["costs"] = [];

  for (const entry of entries) {
    const normalizedEntry = normalizeEntry(entry);
    const normalizedType = String(entry.type ?? "").toLowerCase();

    if (normalizedType === "income" || normalizedType === "revenue") {
      revenues.push(normalizedEntry);
      continue;
    }

    if (normalizedType === "expense" || normalizedType === "cost") {
      costs.push(normalizedEntry);
      continue;
    }

    if (normalizedEntry.amount < 0) {
      revenues.push({
        ...normalizedEntry,
        amount: Math.abs(normalizedEntry.amount),
      });
      continue;
    }

    costs.push(normalizedEntry);
  }

  return { revenues, costs };
}

export async function loadFinancePageData(accessToken: string | null) {
  const headers: HeadersInit = accessToken ? { Authorization: `Bearer ${accessToken}` } : {};

  const [stateResponse, initialBankState, allCategories] = await Promise.all([
    httpGetFinanceState<{
      revenues?: FinanceEntry[];
      costs?: FinanceEntry[];
      investmentSettings?: unknown;
    }>(headers),
    httpGetPlaidState(headers),
    httpGetFinanceCategories(headers),
  ]);

  // null when the request failed: the page must not treat that as "no data", or the first edit
  // would save empty lists over the user's real ones.
  const initialFinanceState: FinanceStatePayload | null = stateResponse
    ? {
        revenues: (Array.isArray(stateResponse.revenues) ? stateResponse.revenues : []).map(normalizeEntry),
        costs: (Array.isArray(stateResponse.costs) ? stateResponse.costs : []).map(normalizeEntry),
        investmentSettings: normalizeInvestmentSettings(stateResponse.investmentSettings),
      }
    : null;

  return {
    initialFinanceState,
    initialBankState,
    allCategories: Array.isArray(allCategories) ? allCategories : [],
  };
}
