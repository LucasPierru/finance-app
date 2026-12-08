import type { PageServerLoad } from "./$types";
import { httpGetBudgetPlans } from "#lib/requests/budget.ts";
import { httpGetGoals } from "#lib/requests/goals.ts";

export const load: PageServerLoad = async ({ locals }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;

  const [budgetPlans, goals] = await Promise.all([httpGetBudgetPlans(headers), httpGetGoals(headers)]);

  return {
    budgetPlans: Array.isArray(budgetPlans) ? budgetPlans : [],
    goals: goals ?? [],
  };
};
