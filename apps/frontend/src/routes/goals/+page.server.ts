import type { PageServerLoad } from "./$types";
import { httpGetGoals } from "#lib/requests/goals.ts";

export const load: PageServerLoad = async ({ locals }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;
  return { goals: await httpGetGoals(headers) };
};
