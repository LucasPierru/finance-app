import type { Goal, GoalKind } from "@finance-app/shared-types";

/** What the budget sets aside for goals this month (the server's `budgetAmount`, summed). */
export function goalsBudgetTotal(goals: Goal[]): number {
  return goals.reduce((sum, g) => sum + g.budgetAmount, 0);
}

/** Still being saved for, needs something this month, and this month's question is unanswered. */
export function needsCheckIn(goal: Goal): boolean {
  return goal.status === "active" && goal.monthlyNeed > 0 && goal.thisMonth === null;
}

/** "December" for the current month. */
export function currentMonthName(today = new Date()): string {
  return today.toLocaleDateString("en-CA", { month: "long" });
}

/** "Dec" for a `YYYY-MM` month. */
export function shortMonth(month: string): string {
  const [year, m] = month.split("-").map(Number);
  return new Date(year, m - 1, 1).toLocaleDateString("en-CA", { month: "short" });
}

export function kindLabel(kind: GoalKind): string {
  return kind === "goal" ? "Savings goal" : "Buffer fund";
}

/**
 * Preview of the server's `monthlyNeed` for a goal not saved yet (the form). The server's
 * `goals::monthly_need` is the rule; keep the two in step.
 */
export function previewNeed(
  kind: GoalKind,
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
