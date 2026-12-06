import { Router, type Request } from "express";
import { getAuthenticatedUser } from "@middleware/auth";
import type { CreateLinkTokenBody, ExchangePublicTokenBody } from "@finance-app/shared-types";
import { createLinkToken, disconnectBank, exchangePublicToken, getConnectionState, syncBankData } from "@services/plaid";

const plaidRouter = Router();

plaidRouter.get("/state", async (req, res, next) => {
  try {
    res.json(await getConnectionState(getAuthenticatedUser(req).userId));
  } catch (error) {
    next(error);
  }
});

plaidRouter.post("/link-token", async (req: Request<Record<string, string>, object, CreateLinkTokenBody>, res, next) => {
  try {
    res.json(await createLinkToken(getAuthenticatedUser(req).userId, req.body?.countryCode));
  } catch (error) {
    next(error);
  }
});

plaidRouter.post("/exchange-public-token", async (req: Request<Record<string, string>, object, ExchangePublicTokenBody>, res, next) => {
  try {
    const { publicToken, institutionName } = req.body ?? {};
    res.json(await exchangePublicToken(
      getAuthenticatedUser(req).userId,
      String(publicToken ?? ""),
      institutionName ? String(institutionName) : null,
    ));
  } catch (error) {
    next(error);
  }
});

plaidRouter.post("/sync", async (req, res, next) => {
  try {
    const { connectionState, syncErrors } = await syncBankData(getAuthenticatedUser(req).userId);
    res.json({ ...connectionState, ...(syncErrors.length > 0 && { syncErrors }) });
  } catch (error) {
    next(error);
  }
});

plaidRouter.delete("/connection", async (req: Request<Record<string, string>, object, object, Record<string, string>>, res, next) => {
  try {
    const itemId = req.query.itemId?.trim() || undefined;
    await disconnectBank(getAuthenticatedUser(req).userId, itemId);
    res.json({ connected: false });
  } catch (error) {
    next(error);
  }
});

export { plaidRouter };
