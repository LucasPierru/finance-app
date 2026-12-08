import type { BudgetPlan, BudgetPlanItem, FinanceCategory } from "@finance-app/shared-types";
import type { FinanceItem } from "#lib/stores/finance.ts";

export type Period = "weekly" | "biweekly" | "monthly" | "yearly";

export function toMonthly(amount: number, period: Period): number {
  if (period === "weekly") return (amount * 52) / 12;
  if (period === "biweekly") return (amount * 26) / 12;
  if (period === "yearly") return amount / 12;
  return amount;
}

export function periodLabel(period: Period): string {
  if (period === "weekly") return "/ wk";
  if (period === "biweekly") return "/ 2wk";
  if (period === "yearly") return "/ yr";
  return "/ mo";
}

export type CostItem = FinanceItem & { subCategoryId?: string };

export function planMonthlyIncome(plan: BudgetPlan): number {
  return plan.items
    .filter((i) => i.flow === "income")
    .reduce((sum, i) => sum + toMonthly(i.amount, i.period as Period), 0);
}

/** Monthly spending limits (buffers and goals are added by the caller, from the Goals page). */
export function planMonthlyExpenses(plan: BudgetPlan): number {
  return plan.items
    .filter((i) => (i.flow ?? "expense") === "expense")
    .reduce((sum, i) => sum + toMonthly(i.amount, i.period as Period), 0);
}

/** "Mar 2027" for a `YYYY-MM-DD` target date. */
export function formatTargetMonth(date: string): string {
  const [year, month] = date.split("-").map(Number);
  return new Date(year, month - 1, 1).toLocaleDateString("en-US", { month: "short", year: "numeric" });
}

export function spentForItem(item: BudgetPlanItem, costs: CostItem[]): number {
  if (item.subCategoryId) {
    return costs
      .filter((c) => c.subCategoryId === item.subCategoryId)
      .reduce((sum, c) => sum + c.amount, 0);
  }
  if (!item.categoryId) return 0;
  return costs
    .filter((c) => c.categoryId === item.categoryId)
    .reduce((sum, c) => sum + c.amount, 0);
}

export function itemProgress(
  item: BudgetPlanItem,
  costs: CostItem[],
): { spent: number; monthly: number; pct: number; over: boolean; remaining: number } {
  const monthly = toMonthly(item.amount, item.period as Period);
  const spent = spentForItem(item, costs);
  const raw = monthly > 0 ? (spent / monthly) * 100 : 0;
  const pct = Math.min(raw, 100);
  return { spent, monthly, pct, over: spent > monthly, remaining: monthly - spent };
}

export function buildCurrentMonthCosts(
  categoryBreakdown: Array<{ category: string; totalAmount: number }>,
  subCategoryBreakdown: Array<{ categoryId: string | null; subCategoryId: string; subCategoryName: string; totalAmount: number }>,
  allCategories: FinanceCategory[],
  fallbackCosts: CostItem[],
): CostItem[] {
  if (categoryBreakdown.length === 0) return fallbackCosts;

  const catItems: CostItem[] = categoryBreakdown.map((b, i) => {
    const cat = allCategories.find((c) => c.type === "expense" && c.name === b.category);
    return {
      id: `month-cat-${i}`,
      name: b.category,
      category: b.category,
      categoryId: cat?.id,
      amount: b.totalAmount,
      rawAmount: b.totalAmount.toFixed(2),
      frequency: "monthly" as const,
    };
  });

  const subItems: CostItem[] = subCategoryBreakdown.map((s, i) => ({
    id: `month-sub-${i}`,
    name: s.subCategoryName,
    category: s.subCategoryName,
    categoryId: s.categoryId ?? undefined,
    subCategoryId: s.subCategoryId,
    amount: s.totalAmount,
    rawAmount: s.totalAmount.toFixed(2),
    frequency: "monthly" as const,
  }));

  return [...catItems, ...subItems];
}

export interface PlanHealth {
  totalBudget: number;
  totalSpent: number;
  overCount: number;
  budgetIncome: number;
  /** What the budget puts aside for goals this month (see `goalsBudgetTotal`). */
  setAside: number;
}

export function buildPlanHealth(plan: BudgetPlan, costs: CostItem[], setAside: number): PlanHealth | null {
  const expenseItems = plan.items.filter((i) => (i.flow ?? "expense") === "expense");
  if (expenseItems.length === 0 && setAside === 0) return null;
  let totalBudget = 0;
  let totalSpent = 0;
  let overCount = 0;
  for (const item of expenseItems) {
    const { spent, monthly, over } = itemProgress(item, costs);
    totalBudget += monthly;
    totalSpent += spent;
    if (over) overCount++;
  }
  const budgetIncome = planMonthlyIncome(plan);
  return { totalBudget, totalSpent, overCount, budgetIncome, setAside };
}

