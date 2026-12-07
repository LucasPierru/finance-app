import type { AuthUser, User } from "@finance-app/shared-types";
import { httpGetAuthMe, httpPostAuthRefresh } from "#lib/requests/auth.ts";

type BackendAuthUser = User;

export interface AuthSession {
  authenticated: boolean;
  accessToken: string | null;
  user: AuthUser | null;
  /**
   * The session couldn't be checked (the backend answered 429 or 5xx, or didn't answer): not
   * the same as signed out, so the cookies are kept and the page shows an error, not the login.
   */
  unavailable?: boolean;
}

export interface AuthSessionResolution {
  auth: AuthSession;
  setCookieHeaders: string[];
}

const ACCESS_TOKEN_COOKIE = "access_token";
const REFRESH_TOKEN_COOKIE = "refresh_token";

function expiredCookieHeaders(): string[] {
  const expired = "Expires=Thu, 01 Jan 1970 00:00:00 GMT; Path=/; HttpOnly; SameSite=Lax";
  return [
    `${ACCESS_TOKEN_COOKIE}=; ${expired}`,
    `${REFRESH_TOKEN_COOKIE}=; ${expired}`,
  ];
}

function unauthenticated(): AuthSession {
  return {
    authenticated: false,
    accessToken: null,
    user: null,
  };
}

function parseCookieHeader(cookieHeader: string | null): Map<string, string> {
  const cookies = new Map<string, string>();

  if (!cookieHeader) {
    return cookies;
  }

  for (const part of cookieHeader.split(";")) {
    const [name, ...valueParts] = part.trim().split("=");
    if (!name || valueParts.length === 0) continue;
    cookies.set(name, valueParts.join("="));
  }

  return cookies;
}

function serializeCookies(cookies: Map<string, string>): string {
  return [...cookies.entries()].map(([name, value]) => `${name}=${value}`).join("; ");
}

function extractCookiePairsFromSetCookie(setCookieHeader: string): Array<[string, string]> {
  const firstSegment = setCookieHeader.split(";")[0]?.trim();
  if (!firstSegment) return [];

  const separatorIndex = firstSegment.indexOf("=");
  if (separatorIndex <= 0) return [];

  const name = firstSegment.slice(0, separatorIndex);
  const value = firstSegment.slice(separatorIndex + 1);

  return [[name, value]];
}

function getSetCookieHeaders(response: Response): string[] {
  const headersWithSetCookie = response.headers as Headers & { getSetCookie?: () => string[] };

  if (typeof headersWithSetCookie.getSetCookie === "function") {
    return headersWithSetCookie.getSetCookie();
  }

  const setCookie = response.headers.get("set-cookie");
  return setCookie ? [setCookie] : [];
}

type CurrentUserResult = { user: BackendAuthUser } | { user: null; unavailable: boolean };

/** `unavailable` when the answer says nothing about the session (429, 5xx, no answer). */
async function fetchCurrentUser(cookieHeader: string): Promise<CurrentUserResult> {
  const meResponse = await httpGetAuthMe({
    method: "GET",
    headers: {
      cookie: cookieHeader,
    },
  }).catch(() => null);

  if (!meResponse) return { user: null, unavailable: true };
  if (!meResponse.ok) {
    return { user: null, unavailable: meResponse.status === 429 || meResponse.status >= 500 };
  }

  const payload = (await meResponse.json().catch(() => ({}))) as { user?: BackendAuthUser };
  return payload.user ? { user: payload.user } : { user: null, unavailable: true };
}

function unavailable(): AuthSessionResolution {
  return { auth: { ...unauthenticated(), unavailable: true }, setCookieHeaders: [] };
}

function toAuthUser(user: BackendAuthUser): AuthUser {
  return {
    id: user.id,
    email: user.email,
    name: user.name ?? "",
    dateOfBirth: user.birthDate,
    onboardingFinished: user.onboardingFinished,
  };
}

export async function resolveAuthSession(cookieHeader: string | null): Promise<AuthSessionResolution> {
  if (!cookieHeader) {
    return {
      auth: unauthenticated(),
      setCookieHeaders: [],
    };
  }

  const direct = await fetchCurrentUser(cookieHeader);
  // Don't spend the refresh token when the backend is only busy or down.
  if (!direct.user && direct.unavailable) return unavailable();
  const directUser = direct.user;
  if (directUser) {
    const accessToken = parseCookieHeader(cookieHeader).get(ACCESS_TOKEN_COOKIE) ?? null;
    return {
      auth: {
        authenticated: true,
        accessToken,
        user: toAuthUser(directUser),
      },
      setCookieHeaders: [],
    };
  }

  const refreshResponse = await httpPostAuthRefresh({
    method: "POST",
    headers: {
      cookie: cookieHeader,
    },
  }).catch(() => null);

  if (!refreshResponse) return unavailable();
  if (!refreshResponse.ok) {
    // Clear the cookies only when the backend says the refresh token is no good (400 missing,
    // 401 invalid, 404 user gone). After a 5xx or a 429 the token may still be valid: keep it.
    const rejected = [400, 401, 404].includes(refreshResponse.status);
    if (!rejected) return unavailable();
    return {
      auth: unauthenticated(),
      setCookieHeaders: expiredCookieHeaders(),
    };
  }

  const setCookieHeaders = getSetCookieHeaders(refreshResponse);
  const existingCookies = parseCookieHeader(cookieHeader);

  for (const setCookieHeader of setCookieHeaders) {
    for (const [name, value] of extractCookiePairsFromSetCookie(setCookieHeader)) {
      existingCookies.set(name, value);
    }
  }

  const refreshedCookieHeader = serializeCookies(existingCookies);
  const refreshed = await fetchCurrentUser(refreshedCookieHeader);
  const refreshedUser = refreshed.user;

  if (!refreshedUser) {
    // Keep the new cookies either way: the refresh token in them is the one that's valid now.
    return {
      auth: { ...unauthenticated(), unavailable: refreshed.unavailable },
      setCookieHeaders,
    };
  }

  const accessToken = existingCookies.get(ACCESS_TOKEN_COOKIE) ?? null;
  return {
    auth: {
      authenticated: true,
      accessToken,
      user: toAuthUser(refreshedUser),
    },
    setCookieHeaders,
  };
}
