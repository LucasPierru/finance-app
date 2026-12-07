import type { PageServerLoad } from "./$types";
import { httpGetNetWorth } from "#lib/requests/netWorth.ts";

export type NetWorthView = "1m" | "1y" | "all";
const VIEWS: NetWorthView[] = ["1m", "1y", "all"];

export const load: PageServerLoad = async ({ locals, url }) => {
  const accessToken = locals.auth.accessToken;
  const headers = accessToken ? { Authorization: `Bearer ${accessToken}` } : undefined;
  const requested = url.searchParams.get("range") as NetWorthView | null;
  const view = requested && VIEWS.includes(requested) ? requested : "1y";

  // At least a year, for "Up $X in a year" whatever the chart shows; 1M is cut from it.
  return { view, netWorth: await httpGetNetWorth(view === "all" ? "all" : "year", headers) };
};
