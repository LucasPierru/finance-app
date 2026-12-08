import type { PageServerLoad } from "./$types";
import { httpGetTransactions, httpGetTransactionSummaries } from "#lib/requests/transactions.ts";
import { httpGetBudgetPlans } from "#lib/requests/budget.ts";
import { httpGetNetWorth } from "#lib/requests/netWorth.ts";
import { httpGetGoals } from "#lib/requests/goals.ts";
import { getMonthKey, getPreviousMonthKey } from "#lib/utils/date.ts";

export const load: PageServerLoad = async ({ locals, url }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;

  const requested = url.searchParams.get("month") ?? "";
  const month = /^\d{4}-(0[1-9]|1[0-2])$/.test(requested) ? requested : getMonthKey(new Date());
  const previousMonth = getPreviousMonthKey(month);

  // The latest few, for "Recent"; the full list is on /transactions.
  const transactionsParams = new URLSearchParams({ month, page: "1", pageSize: "7" });

  const [pagedTransactions, budgetPlans, summaries, netWorth, goals] = await Promise.all([
    httpGetTransactions(transactionsParams, headers),
    httpGetBudgetPlans(headers),
    httpGetTransactionSummaries(month, previousMonth, headers),
    httpGetNetWorth("year", headers),
    httpGetGoals(headers),
  ]);

  return {
    pagedTransactions: pagedTransactions ?? null,
    currentMonthSummary: summaries?.current ?? null,
    previousMonthSummary: summaries?.previous ?? null,
    txMonth: month,
    budgetPlans: Array.isArray(budgetPlans) ? budgetPlans : [],
    netWorth,
    goals: goals ?? [],
  };
};
