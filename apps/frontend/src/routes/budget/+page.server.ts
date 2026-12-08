import type { PageServerLoad } from "./$types";
import { httpGetBudgetPlans } from "#lib/requests/budget.ts";
import { httpGetGoals } from "#lib/requests/goals.ts";
import { httpGetFinanceCategories } from "#lib/requests/finance.ts";
import { httpGetTransactionSummary } from "#lib/requests/transactions.ts";
import { getMonthKey } from "#lib/utils/date.ts";

export const load: PageServerLoad = async ({ locals, url }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;

  const currentMonth = getMonthKey(new Date());
  const rawMonth = url.searchParams.get("month") ?? currentMonth;
  const month = rawMonth > currentMonth ? currentMonth : rawMonth;

  const [budgetPlans, categories, currentMonthSummary, goals] = await Promise.all([
    httpGetBudgetPlans(headers) ?? [],
    httpGetFinanceCategories(headers) ?? [],
    httpGetTransactionSummary(new URLSearchParams({ month }), headers),
    httpGetGoals(headers),
  ]);

  return {
    budgetPlans: Array.isArray(budgetPlans) ? budgetPlans : [],
    allCategories: Array.isArray(categories) ? categories : [],
    expenseCategories: Array.isArray(categories) ? categories.filter((c) => c.type === "expense") : [],
    currentMonthSummary: currentMonthSummary ?? null,
    goals: goals ?? [],
    month,
  };
};
