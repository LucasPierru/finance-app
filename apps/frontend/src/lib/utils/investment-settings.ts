import type { InvestmentSettings } from "@finance-app/shared-types";

/** Same values as `InvestmentSettings::default()` in the backend's models.rs. */
export const DEFAULT_INVESTMENT_SETTINGS: InvestmentSettings = {
  annualReturn: 7,
  years: 20,
  initialAmount: 0,
  dividendYield: 2,
  incomeGrowth: 2,
  expenseGrowth: 2,
  fiTarget: 0,
  pessimisticReturn: 4,
  optimisticReturn: 10,
  showPessimistic: true,
  showOptimistic: true,
  inflationRate: 3,
  showRealValues: false,
};

/** The fields edited on the Settings page; "Reset Projection Defaults" resets only these. */
export const BASE_PROJECTION_FIELDS = [
  "annualReturn",
  "years",
  "initialAmount",
  "dividendYield",
  "incomeGrowth",
  "expenseGrowth",
] as const satisfies ReadonlyArray<keyof InvestmentSettings>;

/** Reads settings from an API payload; anything missing or invalid takes its default value. */
export function normalizeInvestmentSettings(value: unknown): InvestmentSettings {
  const source = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const result: Record<string, number | boolean> = { ...DEFAULT_INVESTMENT_SETTINGS };

  for (const [key, fallback] of Object.entries(DEFAULT_INVESTMENT_SETTINGS)) {
    const raw = source[key];
    if (typeof fallback === "boolean") {
      if (typeof raw === "boolean") result[key] = raw;
    } else if (raw !== null && raw !== undefined && raw !== "" && Number.isFinite(Number(raw))) {
      result[key] = Number(raw);
    }
  }
  return result as InvestmentSettings;
}
