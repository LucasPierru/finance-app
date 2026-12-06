import { Router, type Request } from "express";
import { getAuthenticatedUser } from "@middleware/auth";
import type { UpdateSettingsBody } from "@finance-app/shared-types";
import { getSettings, updateSettings } from "@services/settings";

const settingsRouter = Router();

settingsRouter.get("/", async (req, res, next) => {
  try {
    res.json(await getSettings(getAuthenticatedUser(req).userId));
  } catch (error) {
    next(error);
  }
});

settingsRouter.put("/", async (req: Request<Record<string, string>, object, UpdateSettingsBody>, res, next) => {
  try {
    res.json(await updateSettings(getAuthenticatedUser(req).userId, req.body));
  } catch (error) {
    next(error);
  }
});

export { settingsRouter };
