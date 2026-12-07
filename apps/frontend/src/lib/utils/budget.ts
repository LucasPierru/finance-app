import type { BudgetPlan, BudgetPlanItem, CreateBudgetPlanBody, FinanceCategory } from "@finance-app/shared-types";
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

/** A spending limit or expected income, tracked against the month's transactions. */
export function isSpendingItem(item: BudgetPlanItem): boolean {
  return (item.kind ?? "spending") === "spending";
}

/** A buffer fund or a savings goal: money put aside each month (`setAside`, from the server). */
export function isFundItem(item: BudgetPlanItem): boolean {
  return item.kind === "buffer" || item.kind === "goal";
}

export function planMonthlyIncome(plan: BudgetPlan): number {
  return plan.items
    .filter((i) => isSpendingItem(i) && i.flow === "income")
    .reduce((sum, i) => sum + toMonthly(i.amount, i.period as Period), 0);
}

/** What the plan sends to buffers and goals this month. */
export function planMonthlySetAside(plan: BudgetPlan): number {
  return plan.items.filter(isFundItem).reduce((sum, i) => sum + i.setAside, 0);
}

/** Monthly spending limits plus what is set aside for buffers and goals. */
export function planMonthlyExpenses(plan: BudgetPlan): number {
  const spending = plan.items
    .filter((i) => isSpendingItem(i) && (i.flow ?? "expense") === "expense")
    .reduce((sum, i) => sum + toMonthly(i.amount, i.period as Period), 0);
  return spending + planMonthlySetAside(plan);
}

/** The request body that saves `plan` again as it is, for example after changing a saved amount. */
export function planToBody(plan: BudgetPlan): CreateBudgetPlanBody {
  return {
    name: plan.name,
    items: plan.items.map((i) => ({
      categoryId: i.categoryId,
      subCategoryId: i.subCategoryId,
      amount: i.amount,
      period: i.period,
      flow: i.flow,
      kind: i.kind,
      name: i.name,
      targetAmount: i.targetAmount,
      savedAmount: i.savedAmount,
      targetDate: i.targetDate,
    })),
  };
}

/**
 * Preview of the server's `setAside` for a line not saved yet (the plan form). The server's
 * `budget_plans::set_aside` is the rule; keep the two in step.
 */
export function previewSetAside(
  kind: "buffer" | "goal",
  monthly: number,
  target: number,
  saved: number,
  targetMonth: string,
  today = new Date(),
): number {
  const missing = Math.max(target - saved, 0);
  let value: number;
  if (kind === "buffer") {
    value = Math.min(monthly, missing);
  } else {
    const [year, month] = targetMonth.split("-").map(Number);
    const months = Number.isFinite(year) && Number.isFinite(month)
      ? year * 12 + (month - 1) - (today.getFullYear() * 12 + today.getMonth())
      : 1;
    value = missing / Math.max(months, 1);
  }
  return Math.round(value * 100) / 100;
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
  /** Monthly amount put aside for buffers and goals. */
  setAside: number;
}

export function buildPlanHealth(plan: BudgetPlan, costs: CostItem[]): PlanHealth | null {
  const expenseItems = plan.items.filter((i) => isSpendingItem(i) && (i.flow ?? "expense") === "expense");
  const setAside = planMonthlySetAside(plan);
  if (expenseItems.length === 0 && !plan.items.some(isFundItem)) return null;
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

const SPENT_OK = "hsl(142 71% 45% / 0.85)";
const SPENT_OVER = "hsl(0 72% 51% / 0.85)";
const SPENT_WARN = "hsl(43 96% 56% / 0.85)";

export function spentColor(spent: number, budget: number): string {
  if (budget <= 0) return SPENT_OK;
  const pct = spent / budget;
  if (pct > 1) return SPENT_OVER;
  if (pct >= 0.85) return SPENT_WARN;
  return SPENT_OK;
}
