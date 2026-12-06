import { Router, type Request } from "express";
import { getAuthenticatedUser } from "@middleware/auth";
import type { CreateBudgetPlanBody, UpdateBudgetPlanBody } from "@finance-app/shared-types";
import {
  addBudgetPlan,
  editBudgetPlan,
  favoriteBudgetPlan,
  listBudgetPlans,
  removeBudgetPlan,
} from "@services/budget";

export const budgetRouter = Router();

budgetRouter.get("/", async (req, res, next) => {
  try {
    res.json(await listBudgetPlans(getAuthenticatedUser(req).userId));
  } catch (error) {
    next(error);
  }
});

budgetRouter.post("/", async (req: Request<Record<string, string>, object, CreateBudgetPlanBody>, res, next) => {
  try {
    res.status(201).json(await addBudgetPlan(getAuthenticatedUser(req).userId, req.body));
  } catch (error) {
    next(error);
  }
});

budgetRouter.put("/:id", async (req: Request<{ id: string }, object, UpdateBudgetPlanBody>, res, next) => {
  try {
    res.json(await editBudgetPlan(getAuthenticatedUser(req).userId, req.params.id, req.body));
  } catch (error) {
    next(error);
  }
});

budgetRouter.put("/:id/favorite", async (req: Request<{ id: string }>, res, next) => {
  try {
    await favoriteBudgetPlan(getAuthenticatedUser(req).userId, req.params.id);
    res.status(204).send();
  } catch (error) {
    next(error);
  }
});

budgetRouter.delete("/:id", async (req: Request<{ id: string }>, res, next) => {
  try {
    await removeBudgetPlan(getAuthenticatedUser(req).userId, req.params.id);
    res.status(204).send();
  } catch (error) {
    next(error);
  }
});
