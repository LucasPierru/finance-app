import { Router } from "express";
import { getAuthenticatedUser } from "@middleware/auth";
import { getFinancialProfile } from "@services/user";

const userRouter = Router();

userRouter.get("/finance", async (req, res, next) => {
  try {
    res.json(await getFinancialProfile(getAuthenticatedUser(req).userId));
  } catch (error) {
    next(error);
  }
});

export { userRouter };
