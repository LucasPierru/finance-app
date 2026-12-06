import { AppError } from "@lib/errors";
import type { Budget, BudgetPlan, CreateBudgetBody, CreateBudgetPlanBody, UpdateBudgetBody, UpdateBudgetPlanBody } from "@finance-app/shared-types";
import type { BudgetPlanItem } from "@lib/types";
import { getBudgets, createBudget, updateBudget, deleteBudget } from "@repositories/budget";
import { getBudgetPlans, createBudgetPlan, updateBudgetPlan, setFavoriteBudgetPlan, deleteBudgetPlan } from "@repositories/budget-plan";

type ValidatedPlanItem = {
  categoryId: string | null;
  subCategoryId: string | null;
  amount: number;
  period: BudgetPlanItem["period"];
  flow: "income" | "expense";
};

function validatePlanItem(
  item: NonNullable<CreateBudgetPlanBody["items"]>[number],
  index: number,
): ValidatedPlanItem {
  const amount = Number(item.amount);
  if (!Number.isFinite(amount) || amount <= 0) {
    throw new AppError(400, `Item ${index + 1}: amount must be a positive number`);
  }
  const { period } = item;
  if (period !== "weekly" && period !== "biweekly" && period !== "monthly" && period !== "yearly") {
    throw new AppError(400, `Item ${index + 1}: period must be weekly, biweekly, monthly, or yearly`);
  }
  return {
    categoryId: item.categoryId ?? null,
    subCategoryId: item.subCategoryId ?? null,
    amount,
    period,
    flow: item.flow === "income" ? "income" : "expense",
  };
}

export async function listBudgets(userId: string): Promise<Budget[]> {
  return getBudgets(userId);
}

export async function addBudget(userId: string, body: CreateBudgetBody): Promise<Budget> {
  const { name, amount, period, categoryId } = body;

  if (!name || typeof name !== "string" || !name.trim()) {
    throw new AppError(400, "Budget name is required");
  }
  const parsedAmount = Number(amount);
  if (!Number.isFinite(parsedAmount) || parsedAmount <= 0) {
    throw new AppError(400, "Amount must be a positive number");
  }
  if (period !== "weekly" && period !== "monthly" && period !== "yearly") {
    throw new AppError(400, "Period must be weekly, monthly, or yearly");
  }

  return createBudget(userId, name.trim(), parsedAmount, period, categoryId ?? null);
}

export async function editBudget(userId: string, id: string, body: UpdateBudgetBody): Promise<Budget> {
  const { name, amount, period, categoryId } = body;
  const fields: Parameters<typeof updateBudget>[2] = {};

  if (name !== undefined) {
    if (typeof name !== "string" || !name.trim()) {
      throw new AppError(400, "Budget name must be a non-empty string");
    }
    fields.name = name.trim();
  }
  if (amount !== undefined) {
    const parsedAmount = Number(amount);
    if (!Number.isFinite(parsedAmount) || parsedAmount <= 0) {
      throw new AppError(400, "Amount must be a positive number");
    }
    fields.amount = parsedAmount;
  }
  if (period !== undefined) {
    if (period !== "weekly" && period !== "monthly" && period !== "yearly") {
      throw new AppError(400, "Period must be weekly, monthly, or yearly");
    }
    fields.period = period;
  }
  if (Object.prototype.hasOwnProperty.call(body, "categoryId")) {
    fields.categoryId = categoryId ?? null;
  }

  return updateBudget(userId, id, fields);
}

export async function removeBudget(userId: string, id: string): Promise<void> {
  return deleteBudget(userId, id);
}

export async function listBudgetPlans(userId: string): Promise<BudgetPlan[]> {
  return getBudgetPlans(userId);
}

export async function addBudgetPlan(userId: string, body: CreateBudgetPlanBody): Promise<BudgetPlan> {
  const { name, items } = body;

  if (!name || typeof name !== "string" || !name.trim()) {
    throw new AppError(400, "Budget plan name is required");
  }
  if (!Array.isArray(items) || items.length === 0) {
    throw new AppError(400, "At least one item is required");
  }

  return createBudgetPlan(userId, name.trim(), items.map(validatePlanItem));
}

export async function editBudgetPlan(userId: string, id: string, body: UpdateBudgetPlanBody): Promise<BudgetPlan> {
  const { name, items } = body;

  if (!name || typeof name !== "string" || !name.trim()) {
    throw new AppError(400, "Budget plan name is required");
  }
  if (!Array.isArray(items) || items.length === 0) {
    throw new AppError(400, "At least one item is required");
  }

  return updateBudgetPlan(userId, id, name.trim(), items.map(validatePlanItem));
}

export async function favoriteBudgetPlan(userId: string, id: string): Promise<void> {
  return setFavoriteBudgetPlan(userId, id);
}

export async function removeBudgetPlan(userId: string, id: string): Promise<void> {
  return deleteBudgetPlan(userId, id);
}
