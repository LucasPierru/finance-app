import cors from "cors";
import express, { type NextFunction, type Request, type Response } from "express";
import rateLimit from "express-rate-limit";
import { serverEnv } from "@config/env";
import { pool } from "@db/pool";
import { AppError } from "@lib/errors";
import { requireAuth } from "@middleware/auth";
import { authRouter } from "@routes/auth";
import { budgetRouter } from "@routes/budget";
import { plaidRouter } from "@routes/plaid";
import { settingsRouter } from "@routes/settings";
import { transactionsRouter } from "@routes/transactions";
import { userRouter } from "@routes/user";

const app = express();

app.use(
  cors({
    origin: serverEnv.frontendOrigin,
    credentials: true,
    methods: ["GET", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"],
    allowedHeaders: ["Content-Type", "Authorization"]
  }),
);
app.use(express.json());
app.use(
  rateLimit({
    windowMs: 60 * 1000,
    limit: 120,
    standardHeaders: "draft-8",
    legacyHeaders: false,
    message: { message: "Too many requests, please try again later." },
  }),
);

app.get("/health", async (_req: Request, res: Response, next: NextFunction) => {
  try {
    await pool.query("SELECT 1");
    res.json({ ok: true });
  } catch (error) {
    console.error("Health check failed:", error);
    next(error);
  }
});

app.use("/v1/auth", authRouter);
app.use("/v1/budgets", requireAuth, budgetRouter);
app.use("/v1/plaid", requireAuth, plaidRouter);
app.use("/v1/settings", requireAuth, settingsRouter);
app.use("/v1/transactions", requireAuth, transactionsRouter);
app.use("/v1/user", requireAuth, userRouter);

app.use((error: Error, req: Request, res: Response, _next: NextFunction) => {
  console.error(`[${req.method} ${req.path}] Error:`, error, new Date().toISOString());
  const statusCode = error instanceof AppError ? error.statusCode : 500;
  res.status(statusCode).json({ message: error.message || "Internal server error" });
});

app.listen(serverEnv.port, () => {
  console.log(`Server listening on http://localhost:${serverEnv.port}`);
});
