import type { Handle } from "@sveltejs/kit/hooks";
import { resolveAuthSession } from "#lib/server/auth.ts";

export const handle: Handle = async ({ event, resolve }) => {
  const { auth, setCookieHeaders } = await resolveAuthSession(event.request.headers.get("cookie"));
  event.locals.auth = auth;

  const response = await resolve(event);

  for (const setCookieHeader of setCookieHeaders) {
    response.headers.append("set-cookie", setCookieHeader);
  }

  return response;
};
