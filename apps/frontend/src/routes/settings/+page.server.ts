import type { PageServerLoad } from "./$types";
import { httpGetCategoryRules } from "#lib/requests/transactions.ts";

export const load: PageServerLoad = async ({ locals }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;
  return { categoryRules: await httpGetCategoryRules(headers) };
};
