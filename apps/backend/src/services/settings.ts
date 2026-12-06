import type { InvestmentSettings, UpdateSettingsBody } from "@finance-app/shared-types";
import { parseSettings } from "@lib/finance-input";
import { defaultInvestmentSettings, getInvestmentSettings, replaceInvestmentSettings } from "@repositories/settings";

export async function getSettings(userId: string): Promise<InvestmentSettings> {
  return getInvestmentSettings(userId);
}

export async function updateSettings(userId: string, body: UpdateSettingsBody): Promise<InvestmentSettings> {
  const settings = parseSettings(body ?? defaultInvestmentSettings);
  return replaceInvestmentSettings(userId, settings);
}
