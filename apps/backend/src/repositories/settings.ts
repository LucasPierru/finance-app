import { pool } from "@db/pool";
import type { InvestmentSettings } from "@finance-app/shared-types";

export const defaultInvestmentSettings: InvestmentSettings = {
  annualReturn: 7,
  years: 20,
  initialAmount: 0,
  dividendYield: 2,
  incomeGrowth: 2,
  expenseGrowth: 2,
};

function mapSettings(row: Record<string, unknown> | undefined): InvestmentSettings {
  if (!row) return defaultInvestmentSettings;
  return {
    annualReturn: Number(row.annual_return),
    years: Number(row.years),
    initialAmount: Number(row.initial_amount),
    dividendYield: Number(row.dividend_yield),
    incomeGrowth: Number(row.income_growth),
    expenseGrowth: Number(row.expense_growth),
  };
}

export async function getInvestmentSettings(userId: string): Promise<InvestmentSettings> {
  const result = await pool.query(
    `SELECT annual_return, years, initial_amount, dividend_yield, income_growth, expense_growth
     FROM investment_settings WHERE user_id = $1`,
    [userId],
  );
  return mapSettings(result.rows[0]);
}

export async function replaceInvestmentSettings(userId: string, settings: InvestmentSettings): Promise<InvestmentSettings> {
  await pool.query(
    `INSERT INTO investment_settings (
       user_id, annual_return, years, initial_amount, dividend_yield, income_growth, expense_growth, updated_at
     ) VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
     ON CONFLICT (user_id) DO UPDATE SET
       annual_return = EXCLUDED.annual_return,
       years = EXCLUDED.years,
       initial_amount = EXCLUDED.initial_amount,
       dividend_yield = EXCLUDED.dividend_yield,
       income_growth = EXCLUDED.income_growth,
       expense_growth = EXCLUDED.expense_growth,
       updated_at = NOW()`,
    [
      userId,
      settings.annualReturn,
      settings.years,
      settings.initialAmount,
      settings.dividendYield,
      settings.incomeGrowth,
      settings.expenseGrowth,
    ],
  );
  return settings;
}
