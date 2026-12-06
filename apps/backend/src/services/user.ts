import type { FinanceState } from "@finance-app/shared-types";
import { getCategories } from "@repositories/categories";
import { getFinanceEntries } from "@repositories/entries";
import { getInvestmentSettings } from "@repositories/settings";

export async function getFinancialProfile(userId: string): Promise<FinanceState> {
  const [entries, categories, investmentSettings] = await Promise.all([
    getFinanceEntries(userId),
    getCategories(),
    getInvestmentSettings(userId),
  ]);
  return {
    revenues: entries.filter((e) => e.type === "income"),
    costs: entries.filter((e) => e.type === "expense"),
    categories,
    investmentSettings,
  };
}
