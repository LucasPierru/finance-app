import { Router, type Request } from "express";
import { getAuthenticatedUser } from "@middleware/auth";
import type { CreateCategoryBody, CreateEntryBody, CreateManualTransactionBody, ReplaceEntriesBody, UpdateTransactionBody } from "@finance-app/shared-types";
import {
  addCategory,
  addEntry,
  addTransaction,
  getCategories,
  getEntries,
  getSummary,
  isPastMonth,
  listTransactions,
  patchTransaction,
  removeTransaction,
  replaceCosts,
  replaceRevenues,
} from "@services/transactions";

const transactionsRouter = Router();

transactionsRouter.get("/summary", async (
  req: Request<Record<string, string>, object, object, Record<string, string>>,
  res,
  next,
) => {
  try {
    const userId = getAuthenticatedUser(req).userId;
    const { previousMonth, ...rest } = req.query;

    if (previousMonth && /^\d{4}-\d{2}$/.test(previousMonth)) {
      const [current, previous] = await Promise.all([
        getSummary(userId, rest),
        getSummary(userId, { ...rest, month: previousMonth }),
      ]);
      res.json({ current, previous });
    } else {
      if (isPastMonth(rest.month)) res.set("Cache-Control", "private, max-age=3600");
      res.json(await getSummary(userId, rest));
    }
  } catch (error) {
    next(error);
  }
});

transactionsRouter.get("/categories", async (_req, res, next) => {
  try {
    res.json(await getCategories());
  } catch (error) {
    next(error);
  }
});

transactionsRouter.post("/categories", async (req: Request<Record<string, string>, object, CreateCategoryBody>, res, next) => {
  try {
    res.status(201).json(await addCategory(req.body));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.get("/entries", async (req: Request<Record<string, string>, object, object, { type?: string }>, res, next) => {
  try {
    res.json(await getEntries(getAuthenticatedUser(req).userId, req.query?.type));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.post("/entries", async (req: Request<Record<string, string>, object, CreateEntryBody>, res, next) => {
  try {
    res.status(201).json(await addEntry(getAuthenticatedUser(req).userId, req.body));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.put("/revenues", async (req: Request<Record<string, string>, object, ReplaceEntriesBody>, res, next) => {
  try {
    res.json(await replaceRevenues(getAuthenticatedUser(req).userId, req.body));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.put("/costs", async (req: Request<Record<string, string>, object, ReplaceEntriesBody>, res, next) => {
  try {
    res.json(await replaceCosts(getAuthenticatedUser(req).userId, req.body));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.get("/", async (
  req: Request<Record<string, string>, object, object, Record<string, string>>,
  res,
  next,
) => {
  try {
    const userId = getAuthenticatedUser(req).userId;
    if (isPastMonth(req.query.month)) res.set("Cache-Control", "private, max-age=3600");
    res.json(await listTransactions(userId, req.query));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.post("/", async (req: Request<Record<string, string>, object, CreateManualTransactionBody>, res, next) => {
  try {
    res.status(201).json(await addTransaction(getAuthenticatedUser(req).userId, req.body ?? {}));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.patch("/:id", async (req: Request<{ id: string }, object, UpdateTransactionBody>, res, next) => {
  try {
    res.json(await patchTransaction(getAuthenticatedUser(req).userId, req.params.id, req.body));
  } catch (error) {
    next(error);
  }
});

transactionsRouter.delete("/:id", async (req: Request<{ id: string }>, res, next) => {
  try {
    await removeTransaction(getAuthenticatedUser(req).userId, req.params.id);
    res.status(204).send();
  } catch (error) {
    next(error);
  }
});

export { transactionsRouter };
