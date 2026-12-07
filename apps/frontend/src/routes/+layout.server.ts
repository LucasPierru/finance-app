import { error, redirect } from "@sveltejs/kit";
import type { LayoutServerLoad } from "./$types";
import { loadFinancePageData } from "#lib/server/page-data.ts";

export const load: LayoutServerLoad = async ({ url, locals, depends }) => {
  const pathname = url.pathname;
  const isAuthRoute = pathname === "/login" || pathname === "/register";
  const isAuthenticated = locals.auth.authenticated;

  // The backend was busy or down: not a reason to sign anyone out.
  if (locals.auth.unavailable && !isAuthRoute) {
    throw error(503, "Runway can't reach its server right now. Try again in a moment.");
  }

  if (!isAuthenticated && !isAuthRoute) {
    throw redirect(303, "/login");
  }

  if (isAuthenticated && isAuthRoute) {
    throw redirect(303, "/");
  }

  if (!isAuthenticated) return {};

  depends("app:finance");
  return loadFinancePageData(locals.auth.accessToken);
};
