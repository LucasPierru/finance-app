/**
 * What the Overview shows for a month: the finding in its title, the four figures, the
 * cumulative spending chart, the budget lines and what needs the user's attention. Pure
 * functions of the server's data, so the page stays a layout.
 */
import type { BankAccount, BudgetPlan, BudgetPlanItem, FinanceCategory, TransactionSummary } from "@finance-app/shared-types";
import { formatMonthLabelFromKey } from "./date";
import { formatMoney } from "./money";
import { isSpendingItem, itemProgress, type CostItem } from "./budget";

export type MonthClock = {
  /** Days in the month. */
  days: number;
  /** Days that have passed, today included (all of them for a past month). */
  elapsed: number;
  isCurrent: boolean;
  /** Share of the month gone, 0 to 1. */
  progress: number;
};

export function monthClock(monthKey: string, today = new Date()): MonthClock {
  const [year, month] = monthKey.split("-").map(Number);
  const days = new Date(year, month, 0).getDate();
  const isCurrent = today.getFullYear() === year && today.getMonth() + 1 === month;
  const elapsed = isCurrent ? today.getDate() : days;
  return { days, elapsed, isCurrent, progress: elapsed / days };
}

/** Running total of spending, one value per day of the month. */
export function cumulativeByDay(daily: TransactionSummary["dailyExpenseBreakdown"] | undefined, days: number): number[] {
  const perDay = new Array(days).fill(0) as number[];
  for (const entry of daily ?? []) {
    const day = Number(entry.date.slice(8, 10));
    if (day >= 1 && day <= days) perDay[day - 1] += entry.totalAmount;
  }
  let total = 0;
  return perDay.map((value) => (total += value));
}

/** "October", for the month before `monthKey`. */
function monthName(monthKey: string): string {
  return formatMonthLabelFromKey(monthKey).split(" ")[0];
}

export type Figure = { label: string; value: string; note: string; alert?: boolean };

export type MonthStory = {
  title: string;
  figures: Figure[];
  spent: number;
  /** The previous month's spending by the same day, when there's a previous month to compare. */
  previousSameDay: number | null;
};

export function monthStory(
  monthKey: string,
  previousKey: string,
  current: TransactionSummary | null,
  previous: TransactionSummary | null,
  clock: MonthClock,
): MonthStory {
  const income = current?.totalIncome ?? 0;
  const spent = current?.totalExpenses ?? 0;
  const net = income - spent;
  const prevName = monthName(previousKey);
  const thisName = monthName(monthKey);

  const hasPrevious = previous !== null && (previous.totalExpenses > 0 || previous.totalIncome > 0);
  const previousCumulative = hasPrevious ? cumulativeByDay(previous.dailyExpenseBreakdown, 31) : [];
  const previousSameDay = hasPrevious
    ? clock.isCurrent
      ? previousCumulative[Math.min(clock.elapsed, previousCumulative.length) - 1] ?? 0
      : previous.totalExpenses
    : null;

  let title: string;
  if (!current || (spent === 0 && income === 0)) {
    title = clock.isCurrent ? `Nothing recorded for ${thisName} yet` : `Nothing recorded for ${thisName}`;
  } else if (previousSameDay === null) {
    title = clock.isCurrent ? `${formatMoney(spent)} spent so far this month` : `${formatMoney(spent)} spent in ${thisName}`;
  } else {
    const diff = spent - previousSameDay;
    const close = Math.abs(diff) < Math.max(10, previousSameDay * 0.02);
    if (clock.isCurrent) {
      title = close
        ? `Spending is on ${prevName}’s pace`
        : `Spending is ${formatMoney(Math.abs(diff))} ${diff > 0 ? "ahead of" : "behind"} ${prevName}’s pace`;
    } else {
      title = close
        ? `${thisName} cost about the same as ${prevName}`
        : `${thisName} cost ${formatMoney(Math.abs(diff))} ${diff > 0 ? "more" : "less"} than ${prevName}`;
    }
  }

  const previousIncome = hasPrevious ? previous.totalIncome : null;
  const incomeNote =
    previousIncome === null
      ? ""
      : Math.abs(income - previousIncome) <= Math.max(1, previousIncome * 0.01)
        ? `Same as ${prevName}`
        : `${prevName}: ${formatMoney(previousIncome)}`;

  let spentNote = "";
  let spentAlert = false;
  if (previousSameDay !== null && previousSameDay > 0) {
    const change = (spent - previousSameDay) / previousSameDay;
    const when = clock.isCurrent ? `${prevName} ${clock.elapsed}` : prevName;
    spentNote = `${change >= 0 ? "+" : "−"}${Math.round(Math.abs(change) * 100)}% vs ${when}`;
    spentAlert = change > 0.1;
  }

  const previousNet = hasPrevious ? previous.totalIncome - previous.totalExpenses : null;
  const figures: Figure[] = [
    { label: "Income", value: formatMoney(income), note: incomeNote },
    { label: "Spent", value: formatMoney(spent), note: spentNote, alert: spentAlert },
    {
      label: "Net",
      value: formatMoney(net, { sign: "always" }),
      note: previousNet === null ? "" : `${prevName}: ${formatMoney(previousNet, { sign: "always" })}`,
    },
  ];
  if (income > 0) {
    figures.push({
      label: "Kept",
      value: `${Math.round((Math.max(net, 0) / income) * 100)}%`,
      note: clock.isCurrent ? "of income so far" : "of income",
    });
  }

  return { title, figures, spent, previousSameDay };
}

export type BudgetLine = {
  id: string;
  name: string;
  spent: number;
  budget: number;
  /** Bar length, 0 to 1. */
  share: number;
  over: boolean;
};

export function lineName(item: BudgetPlanItem): string {
  return item.name ?? item.subCategoryName ?? item.categoryName ?? "Unnamed line";
}

/** The plan's spending lines (not income, buffers or goals) with what was spent this month. */
export function budgetLines(plan: BudgetPlan | null, costs: CostItem[]): BudgetLine[] {
  if (!plan) return [];
  return plan.items
    .filter((item) => isSpendingItem(item) && (item.flow ?? "expense") === "expense")
    .map((item) => {
      const { spent, monthly, over } = itemProgress(item, costs);
      return {
        id: item.id,
        name: lineName(item),
        spent,
        budget: monthly,
        share: monthly > 0 ? Math.min(spent / monthly, 1) : spent > 0 ? 1 : 0,
        over,
      };
    });
}

export type UnbudgetedCategory = {
  /** The app's category, or, for spending without one, Plaid's label (or "Other"). */
  name: string;
  amount: number;
  /** False when the spending has no category of the app's: worth sorting first. */
  categorized: boolean;
  /** The month's transactions behind it, to check or recategorize them. */
  href: string;
};

/**
 * The month's spending that none of the plan's lines covers, by category, largest first. A line on
 * a category covers all of it; a line on a subcategory covers only that subcategory's spending.
 */
export function unbudgetedByCategory(
  plan: BudgetPlan | null,
  summary: TransactionSummary | null | undefined,
  categories: FinanceCategory[],
  monthKey: string,
): UnbudgetedCategory[] {
  if (!summary) return [];
  const lines = (plan?.items ?? []).filter((i) => isSpendingItem(i) && (i.flow ?? "expense") === "expense");
  const wholeCategories = new Set(lines.filter((i) => !i.subCategoryId && i.categoryId).map((i) => i.categoryId));
  const subCategories = new Set(lines.map((i) => i.subCategoryId).filter(Boolean));

  const rows: UnbudgetedCategory[] = [];
  for (const total of summary.categoryBreakdown) {
    const category = categories.find((c) => c.type === "expense" && c.name === total.category);
    const params = new URLSearchParams({ month: monthKey, flow: "expense" });
    if (!category) {
      params.set("view", "uncategorized");
      rows.push({ name: total.category, amount: total.totalAmount, categorized: false, href: `/transactions?${params}` });
      continue;
    }
    if (wholeCategories.has(category.id)) continue;
    const covered = summary.subCategoryBreakdown
      .filter((s) => s.categoryId === category.id && subCategories.has(s.subCategoryId))
      .reduce((sum, s) => sum + s.totalAmount, 0);
    params.set("categoryId", category.id);
    rows.push({ name: category.name, amount: total.totalAmount - covered, categorized: true, href: `/transactions?${params}` });
  }
  return rows.filter((r) => r.amount > 0.5).sort((a, b) => b.amount - a.amount);
}
